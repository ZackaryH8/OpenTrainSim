//! What of the route the map can show: lines, points, and what stands beside the track. None of
//! it changes while driving.

use std::collections::{HashMap, HashSet};

use assets::Library;
use world::{
    BlueprintId, Cargo, Curve, End, Guid, HeightPoint, Network, Node, Property, PropertyKind,
    SectionBlueprint, TransferPoint,
};

use crate::hud::MarkerKind;

/// The curves and heights of each ribbon.
pub type Shapes = HashMap<Guid, (Vec<Curve>, Vec<HeightPoint>)>;

/// A ribbon of track.
#[derive(Debug, Clone)]
pub struct Line {
    curves: Vec<Curve>,
    pub length: f32,
    /// A circle that holds all of it: its middle and how far it reaches, metres.
    pub middle: [f64; 2],
    pub reach: f64,
}

impl Line {
    fn new(curves: &[Curve]) -> Option<Self> {
        let mut line = Self {
            curves: curves.to_vec(),
            length: curves.iter().map(|curve| curve.length).sum(),
            middle: [0.0; 2],
            reach: 0.0,
        };
        let points = line.points(0.0, line.length, 5.0);
        let (mut low, mut high) = ([f64::MAX; 2], [f64::MIN; 2]);
        for point in &points {
            for axis in 0..2 {
                low[axis] = low[axis].min(point[axis]);
                high[axis] = high[axis].max(point[axis]);
            }
        }
        line.middle = [(low[0] + high[0]) / 2.0, (low[1] + high[1]) / 2.0];
        line.reach = (high[0] - low[0]).hypot(high[1] - low[1]) / 2.0 + 5.0;
        (!points.is_empty() && line.reach.is_finite()).then_some(line)
    }

    /// Points from `from` to `to` metres along it whose straight joins stay within `error`
    /// metres of the curves.
    pub fn points(&self, from: f32, to: f32, error: f32) -> Vec<[f64; 2]> {
        let (from, to) = (from.min(to), from.max(to));
        let mut points = Vec::new();
        let mut start = 0.0;
        for curve in &self.curves {
            let (first, last) = (from.max(start), to.min(start + curve.length));
            // False for a damaged curve's NaN too.
            if last > first {
                // A chord of length c across a circle of radius r is c² / 8r away from it.
                let chord = (8.0 * error / curve.sharpest()).sqrt().max(0.5);
                let steps = ((last - first) / chord).ceil().clamp(1.0, 1000.0) as u32;
                let skip = u32::from(!points.is_empty());
                points.extend((skip..=steps).map(|step| {
                    let at = first + (last - first) * step as f32 / steps as f32;
                    curve.at(at - start).position
                }));
            }
            start += curve.length;
        }
        points
    }

    /// The place `at` metres along it, and the way it runs there.
    fn at(&self, at: f32) -> Option<([f64; 2], [f32; 2])> {
        let point = world::point_at(&self.curves, &[], at)?;
        Some(([point.position[0], point.position[2]], point.direction))
    }
}

/// Something that stands beside the track.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub kind: ItemKind,
    pub at: [f64; 2],
    /// East and north: the way it faces.
    pub heading: [f32; 2],
    /// What is written beside it.
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ItemKind {
    Milepost,
    Whistle,
    Signal(Guid),
    Transfer(Cargo),
    StoppingPoint,
    Portal,
    Marker(MarkerKind),
}

/// The part of a ribbon a marker names.
#[derive(Debug, Clone, PartialEq)]
pub struct Stretch {
    pub kind: MarkerKind,
    pub ribbon: Guid,
    pub from: f32,
    pub to: f32,
    pub name: String,
}

/// One end of a tunnel: two lines beside the track there.
pub type TunnelEnd = [[[f64; 2]; 3]; 2];

/// Part of the way points are set: this many metres of a ribbon from one of its ends.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Leg {
    pub ribbon: Guid,
    pub end: End,
    pub metres: f32,
}

/// A node of a set of points.
#[derive(Debug, Clone)]
pub struct Points {
    /// Its place in the network's junctions.
    pub junction: usize,
    pub at: [f64; 2],
    /// Worked by hand.
    pub manual: bool,
    /// The way they lead, by state.
    pub ways: Vec<Vec<Leg>>,
}

/// A place a task can name.
#[derive(Debug, Clone, PartialEq)]
pub struct Place {
    pub at: [f64; 2],
    /// What the fuel or freight there is, if it is for that.
    pub cargo: Option<Cargo>,
    /// The name of the marker its track is on, if it is not a marker itself.
    pub beside: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct Chart {
    pub lines: HashMap<Guid, Line>,
    /// `lines` in an order that is always the same.
    pub order: Vec<Guid>,
    pub items: Vec<Item>,
    pub stretches: Vec<Stretch>,
    pub tunnels: Vec<TunnelEnd>,
    pub points: Vec<Points>,
    /// By the names scenarios know them by.
    pub places: HashMap<String, Place>,
    known: HashSet<Guid>,
}

impl Chart {
    /// The place `at` metres along a ribbon, if it has a shape.
    pub fn on_ribbon(&self, ribbon: Guid, at: f32) -> Option<[f64; 2]> {
        Some(self.lines.get(&ribbon)?.at(at)?.0)
    }

    pub fn new(network: &Network, shapes: &Shapes, library: &Library) -> Self {
        let lines: HashMap<Guid, Line> = shapes
            .iter()
            .filter_map(|(&id, (curves, _))| Some((id, Line::new(curves)?)))
            .collect();
        let mut order: Vec<Guid> = lines.keys().copied().collect();
        order.sort_unstable();
        let mut chart = Self {
            lines,
            order,
            ..Self::default()
        };
        let properties = || {
            network.ribbons.iter().flat_map(|ribbon| {
                let list = ribbon.properties.iter();
                list.map(|property| (ribbon.id, property))
            })
        };
        chart.include(properties(), library);
        chart.find_tunnels(network, library);
        chart.find_points(network);
        chart
    }

    /// Adds what stands on the track: the route's own, or what a scenario puts there.
    pub fn include<'a>(
        &mut self,
        properties: impl Iterator<Item = (Guid, &'a Property)>,
        library: &Library,
    ) {
        let mut cargoes: HashMap<BlueprintId, Option<Cargo>> = HashMap::new();
        let mut transfers = Vec::new();
        for (ribbon, property) in properties {
            let PropertyKind::Item {
                class,
                entity,
                link,
                label,
                title,
                distance,
                signal,
                ..
            } = &property.kind
            else {
                continue;
            };
            let label = label.as_deref().unwrap_or_default();
            let title = match title.any() {
                "" => label,
                title => title,
            };
            let marker = crate::route::marker_kind(entity);
            if let Some(kind) = marker {
                self.stretches.push(Stretch {
                    kind,
                    ribbon,
                    from: property.from,
                    to: property.to,
                    name: title.to_owned(),
                });
            }
            // A signal's other links are not drawn.
            if class == "Signal" && *link != Some(0) {
                continue;
            }
            let Some(placement) = entity.placement else {
                continue;
            };
            if !entity.id.is_null() && !self.known.insert(entity.id) {
                continue;
            }
            // A signal is where its link is on the line, whatever the place of its post.
            let linked = (class == "Signal").then(|| self.on_ribbon(ribbon, property.from));
            let at = linked.flatten().unwrap_or(placement.position.metres());
            let mut cargo = None;
            let (kind, text) = match (class.as_str(), marker) {
                (_, Some(kind)) => (ItemKind::Marker(kind), title.to_owned()),
                ("Milepost", _) => match distance {
                    Some(distance) => (ItemKind::Milepost, distance.to_string()),
                    None => continue,
                },
                ("WhistleSign", _) => (ItemKind::Whistle, String::new()),
                ("Signal", _) => {
                    let name = signal.as_deref().map(world::signal_name);
                    (ItemKind::Signal(entity.id), name.unwrap_or_default())
                }
                ("Portal", _) => (ItemKind::Portal, title.to_owned()),
                ("StoppingPoint", _) => (ItemKind::StoppingPoint, String::new()),
                ("TransferPoint", _) => {
                    let Some(id) = &entity.blueprint else {
                        continue;
                    };
                    cargo = *cargoes
                        .entry(id.clone())
                        .or_insert_with(|| Some(TransferPoint::read(&read(library, id)?)?.cargo));
                    match cargo {
                        Some(cargo) => (ItemKind::Transfer(cargo), title.to_owned()),
                        None => continue,
                    }
                }
                _ => continue,
            };
            if !label.is_empty() {
                if marker.is_none() {
                    transfers.push((label.to_owned(), ribbon, property.from));
                }
                self.places.entry(label.to_owned()).or_insert(Place {
                    at,
                    cargo,
                    beside: None,
                });
            }
            let [east, _, north] = placement.axes[2];
            let long = east.hypot(north);
            self.items.push(Item {
                kind,
                at,
                heading: if long > 0.0 {
                    [east / long, north / long]
                } else {
                    [0.0, 1.0]
                },
                text,
            });
        }
        for (label, ribbon, at) in transfers {
            let beside = self.stretches.iter().find(|stretch| {
                let (low, high) = (stretch.from.min(stretch.to), stretch.from.max(stretch.to));
                stretch.ribbon == ribbon && (low..=high).contains(&at)
            });
            let beside = beside.map(|stretch| stretch.name.clone());
            if let Some(place) = self.places.get_mut(&label) {
                place.beside = place.beside.take().or(beside);
            }
        }
    }

    /// Where stretches of tunnel track end without another going on from there.
    fn find_tunnels(&mut self, network: &Network, library: &Library) {
        let nodes: HashMap<(Guid, End), usize> = network
            .nodes
            .iter()
            .enumerate()
            .flat_map(|(index, node)| {
                let ends = node.connections.iter();
                ends.map(move |c| ((c.ribbon, c.end), index))
            })
            .collect();
        let mut tunnels: HashMap<&BlueprintId, bool> = HashMap::new();
        /// Where an end is: at a node, or in the middle of a ribbon.
        #[derive(PartialEq, Eq, Hash)]
        enum Spot {
            Node(usize),
            Ribbon(Guid, u32),
        }
        // Two ends in one spot cancel.
        let mut ends: HashMap<Spot, (Guid, f32, f32)> = HashMap::new();
        for ribbon in &network.ribbons {
            for property in &ribbon.properties {
                let PropertyKind::Section {
                    blueprint: Some(id),
                    ..
                } = &property.kind
                else {
                    continue;
                };
                let tunnel = *tunnels.entry(id).or_insert_with(|| {
                    read(library, id)
                        .and_then(|bytes| SectionBlueprint::read(&bytes).ok())
                        .is_some_and(|section| section.tunnel)
                });
                if !tunnel {
                    continue;
                }
                let (low, high) = (
                    property.from.min(property.to),
                    property.from.max(property.to),
                );
                // The tunnel is towards the finish from its low end.
                for (at, away) in [(low, -1.0), (high, 1.0)] {
                    let node = |end| nodes.get(&(ribbon.id, end)).copied().map(Spot::Node);
                    let spot = if at <= 0.0 {
                        node(End::Start)
                    } else if at >= ribbon.length {
                        node(End::Finish)
                    } else {
                        None
                    };
                    let spot = spot.unwrap_or(Spot::Ribbon(ribbon.id, at.to_bits()));
                    if ends.remove(&spot).is_none() {
                        ends.insert(spot, (ribbon.id, at, away));
                    }
                }
            }
        }
        let mut ends: Vec<_> = ends.into_values().collect();
        ends.sort_by(|a, b| {
            (a.0, a.1)
                .partial_cmp(&(b.0, b.1))
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        self.tunnels = ends
            .into_iter()
            .filter_map(|(ribbon, at, away)| {
                let (place, [dx, dz]) = self.lines.get(&ribbon)?.at(at)?;
                Some(wings(place, [dx * away, dz * away]))
            })
            .collect();
    }

    fn find_points(&mut self, network: &Network) {
        // The nodes of each junction, by their number in it.
        let mut parts: HashMap<(usize, i32), &Node> = HashMap::new();
        for node in &network.nodes {
            if let Some(part) = node.junction {
                parts.insert(part, node);
            }
        }
        for node in &network.nodes {
            let Some((index, number)) = node.junction else {
                continue;
            };
            let Some(junction) = network.junctions.get(index) else {
                continue;
            };
            let part = |number: i32| parts.get(&(index, number)).copied();
            let Some(ways) = ways(&junction.kind, number, node, part) else {
                continue;
            };
            let at = node.connections.iter().find_map(|c| {
                let line = self.lines.get(&c.ribbon)?;
                let at = if c.end == End::Start {
                    0.0
                } else {
                    line.length
                };
                Some(line.at(at)?.0)
            });
            if let Some(at) = at {
                self.points.push(Points {
                    junction: index,
                    at,
                    manual: junction.manual,
                    ways,
                });
            }
        }
    }
}

fn read(library: &Library, id: &BlueprintId) -> Option<Vec<u8>> {
    library
        .read_blueprint(&id.provider, &id.product, &id.path)?
        .ok()
}

/// The lines beside the track at the end of a tunnel; `away` leads out of it. Each starts 1.5 m
/// from the middle of the track, goes 4 m further, then 2 m out.
fn wings([x, z]: [f64; 2], away: [f32; 2]) -> TunnelEnd {
    let [dx, dz] = away.map(f64::from);
    [1.0, -1.0].map(|side| {
        let across = |metres: f64| [x - dz * side * metres, z + dx * side * metres];
        let [far_x, far_z] = across(5.5);
        [
            across(1.5),
            [far_x, far_z],
            [far_x + dx * 2.0, far_z + dz * 2.0],
        ]
    })
}

/// What is drawn for each state of the points `node` is part of, as the game chooses it. `None`
/// for the nodes that have no points and for crossings.
/// ASSUMPTION(Q106): turntables, traversers and road junctions are not drawn.
fn ways<'a>(
    kind: &str,
    number: i32,
    node: &'a Node,
    part: impl Fn(i32) -> Option<&'a Node>,
) -> Option<Vec<Vec<Leg>>> {
    // `metres` of what is connection `at` of node `of`. It is from the end that is at node
    // `towards`, or from the ribbon's finish if neither is.
    let leg = |of: i32, at: usize, towards: i32, metres: f32| {
        let ribbon = part(of)?.connections.get(at)?.ribbon;
        let starts = part(towards)?
            .connections
            .iter()
            .any(|c| c.ribbon == ribbon && c.end == End::Start);
        Some(Leg {
            ribbon,
            end: if starts { End::Start } else { End::Finish },
            metres,
        })
    };
    let all = |legs: Vec<Option<Leg>>| legs.into_iter().flatten().collect::<Vec<_>>();
    match (kind, number) {
        ("cTurnoutPattern" | "c3WayPattern", _) => Some(
            node.connections
                .iter()
                .skip(1)
                .map(|c| {
                    vec![Leg {
                        ribbon: c.ribbon,
                        end: c.end,
                        metres: 50.0,
                    }]
                })
                .collect(),
        ),
        ("cSingleSlipPattern", 0 | 1) => {
            let slipping = all(vec![leg(0, 2, 1, 40.0)]);
            let crossing = all(vec![
                leg(2, 0, 2, 25.0),
                leg(2, 2, 2, 25.0),
                leg(2, 3, 2, 25.0),
                leg(2, 1, 0, 25.0),
            ]);
            Some(vec![slipping, crossing.clone(), crossing])
        }
        ("cDoubleSlipPattern", 0..=3) => {
            let slipping = all(vec![leg(0, 2, 1, 40.0), leg(3, 2, 3, 40.0)]);
            let crossing = all(vec![
                leg(0, 1, 4, 25.0),
                leg(2, 1, 2, 25.0),
                leg(3, 1, 4, 25.0),
                leg(1, 1, 3, 25.0),
            ]);
            Some(vec![slipping.clone(), slipping, crossing.clone(), crossing])
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests;

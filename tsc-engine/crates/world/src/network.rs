use std::collections::HashMap;

use crate::signal::SignalData;
use crate::view::{View, read, read_records};
use crate::{BlueprintId, Entity, Error, Guid, LocalisedText, PlatformDescriptor, Position};

/// Track, roads or lofts, as ribbons joined by nodes.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Network {
    pub ribbons: Vec<Ribbon>,
    pub nodes: Vec<Node>,
    pub junctions: Vec<Junction>,
}

/// One piece of track, road or loft.
#[derive(Debug, Clone, PartialEq)]
pub struct Ribbon {
    pub id: Guid,
    /// Metres.
    pub length: f32,
    pub heights: Vec<HeightPoint>,
    pub properties: Vec<Property>,
    /// Empty for track, whose curves are in [tiles of their own](read_curve_tile).
    pub curves: Vec<Curve>,
    pub superelevated: bool,
    /// `ExplicitDirection`: trains are only routed towards its finish, or with `false` its start.
    pub one_way: Option<bool>,
    /// `SimpleValuePropertyEditFlag`: how often its plain values were edited.
    pub edits: u32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HeightPoint {
    /// Metres along the ribbon.
    pub at: f32,
    pub height: f32,
}

/// Where ribbons meet.
#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub connections: Vec<Connection>,
    /// The junction this node belongs to, and which of its nodes this is.
    pub junction: Option<(usize, i32)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Connection {
    pub ribbon: Guid,
    pub end: End,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum End {
    Start,
    Finish,
}

/// Points, slips or a crossing. In a road tile, the pattern of a T or X junction or a corner.
#[derive(Debug, Clone, PartialEq)]
pub struct Junction {
    /// The class in the file, such as `cTurnoutPattern`.
    pub kind: String,
    /// Such as `straightOnState`.
    pub state: String,
    /// Thrown by hand instead of by the signaller.
    pub manual: bool,
    /// Seconds the blades take to move over.
    pub transition_time: f32,
    /// The parts that are drawn.
    pub entities: Vec<Entity>,
}

/// Something that holds for part of a ribbon, or stands beside it.
#[derive(Debug, Clone, PartialEq)]
pub struct Property {
    /// Metres along the ribbon. Equal to `to` for a single point.
    pub from: f32,
    pub to: f32,
    pub kind: PropertyKind,
}

#[derive(Debug, Clone, PartialEq)]
pub enum PropertyKind {
    /// In the route's own unit. Secondary is for slower kinds of train.
    SpeedLimit {
        primary: i32,
        secondary: i32,
    },
    /// What is drawn along the ribbon.
    Section {
        blueprint: Option<BlueprintId>,
        secondary: Option<BlueprintId>,
        electrification: Option<BlueprintId>,
        scale: f32,
    },
    /// Such as `OverheadWires`.
    Electrification(String),
    /// Such as `Yard`.
    LineType(String),
    LineDirection(String),
    TrackRule(Option<BlueprintId>),
    Rumble(Option<BlueprintId>),
    /// Such as `On`.
    SpecialCollision(String),
    /// How uneven the line is.
    RideQuality(f32),
    /// An object linked to the ribbon: a signal, sign, marker and so on.
    Item {
        /// The class in the file without its ending, such as `Signal`.
        class: String,
        entity: Box<Entity>,
        /// Which link of a signal this is. All links share one entity.
        link: Option<i32>,
        /// The name a marker, stopping point or transfer point is known by, such as
        /// `Stevenage Platform 2`.
        label: Option<String>,
        /// The name to show players, where it has one: of markers, portals and transfer points.
        title: Box<LocalisedText>,
        /// The number on a milepost.
        distance: Option<i32>,
        /// The marker's `WaitTime` in seconds, 0 if it has none: how long loading at a platform
        /// takes when the instruction names no longer time.
        wait_time: i32,
        /// Whether `_direction` is `forwards`: a link applies to trains going towards the
        /// ribbon's finish.
        forward: bool,
        /// Set on signals.
        signal: Option<Box<SignalData>>,
    },
    /// How busy a platform is, and its edges.
    Platform(PlatformDescriptor),
    /// Not understood yet. Holds the class in the file.
    Other(String),
}

impl PropertyKind {
    /// A value of the track itself, which a scenario can replace, rather than something beside it.
    pub(crate) fn is_plain(&self) -> bool {
        !matches!(self, Self::Item { .. } | Self::Platform(_) | Self::Other(_))
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Curve {
    pub start: Position,
    /// Unit vector, X and Z.
    pub direction: [f32; 2],
    /// Metres.
    pub length: f32,
    pub shape: CurveShape,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CurveShape {
    Straight,
    Arc {
        /// 1 / radius.
        curvature: f32,
        sign: f32,
    },
    /// Curvature changes evenly with distance.
    Easement {
        sharpness: f32,
        offset: f32,
        l0: f32,
        curve_sign: f32,
        traversal_sign: f32,
        l0_offset: [f32; 4],
        l0_tangent: [f32; 2],
    },
    /// A wire hanging between two points.
    Catenary {
        scale: f32,
        start_offsets: [[f32; 4]; 2],
        end_offsets: [[f32; 4]; 2],
    },
}

/// Reads `Tracks.bin`, or a tile of roads or lofts.
pub fn read_network(bytes: &[u8]) -> Result<Network, Error> {
    read(bytes, |root| {
        let mut network = Network::default();
        for record in root.expect("cRecordSet")?.objects("Record") {
            // Track has one more level. The `Roads.bin` and `Lofts.bin` files stop there.
            let container = match record.class() {
                "Network::cTrackNetwork" => record.object("RibbonContainer")?,
                _ => record,
            };
            let mut junctions = HashMap::new();
            for ribbon in container.objects("Ribbon") {
                network.ribbons.push(read_ribbon(ribbon)?);
                // A road junction's arms are ribbons, and the pattern they share holds its model.
                // Track names turntables here too, which are left alone.
                if let Some(pattern) = ribbon
                    .find("FixedPatternRef")
                    .and_then(|link| link.find("FixedPattern"))
                    .filter(|pattern| pattern.class().starts_with("Network::cRoad"))
                {
                    junction_index(pattern, &mut network.junctions, &mut junctions)?;
                }
            }
            for node in container.objects("Node") {
                let node = read_node(node, &mut network.junctions, &mut junctions)?;
                network.nodes.push(node);
            }
        }
        Ok(network)
    })
}

/// Reads one of the `Track Tiles`: the curves of some ribbons.
///
/// A ribbon's curves are all in one tile. Older routes also have leftovers: curves with a null
/// id, ids without curves, and ribbons whose curves are nowhere.
pub fn read_curve_tile(bytes: &[u8]) -> Result<Vec<(Guid, Vec<Curve>)>, Error> {
    read_records(bytes, |container| {
        let ribbon = Guid::read(container.object("RibbonID")?, "RibbonID")?;
        Ok((ribbon, read_curves(container)?))
    })
}

fn read_ribbon(ribbon: View) -> Result<Ribbon, Error> {
    let heights = ribbon
        .objects("Height")
        .map(|point| {
            Ok(HeightPoint {
                at: point.f32("_position")?,
                height: point.f32("_height")?,
            })
        })
        .collect::<Result<_, Error>>()?;
    Ok(Ribbon {
        id: Guid::read(ribbon, "RibbonID")?,
        length: ribbon.f32("_length")?,
        heights,
        properties: ribbon
            .find("Properties")
            .into_iter()
            .flat_map(|container| container.objects("Property"))
            .map(read_property)
            .collect::<Result<_, _>>()?,
        curves: ribbon.find("Curves").map_or(Ok(Vec::new()), read_curves)?,
        superelevated: ribbon.flag("Superelevated"),
        one_way: read_one_way(ribbon, "ExplicitDirection"),
        edits: ribbon
            .find("Properties")
            .and_then(|container: View| container.find_i32("SimpleValuePropertyEditFlag"))
            .and_then(|edits| edits.try_into().ok())
            .unwrap_or_default(),
    })
}

pub(crate) fn read_one_way(view: View, field: &str) -> Option<bool> {
    match view.find(field)?.find_text("_dir")? {
        "forwards" => Some(true),
        "backwards" => Some(false),
        _ => None,
    }
}

fn read_node<'a>(
    node: View<'a>,
    junctions: &mut Vec<Junction>,
    known: &mut HashMap<u32, usize>,
) -> Result<Node, Error> {
    let connections = node
        .objects("Connection")
        .map(|connection| {
            let position = connection.object("_end")?.f32("Position")?;
            Ok(Connection {
                ribbon: Guid::read(connection, "_id")?,
                // Not always exact: one shipped route has 1.00003.
                end: match position {
                    -0.01..=0.01 => End::Start,
                    0.99..=1.01 => End::Finish,
                    _ => {
                        return Err(Error::Unknown {
                            field: "ribbon end",
                            value: position.to_string(),
                        });
                    }
                },
            })
        })
        .collect::<Result<_, Error>>()?;

    let mut junction = None;
    if let Some(link) = node.find("PatternRef")
        && let Some(pattern) = link.find("Pattern")
    {
        let index = junction_index(pattern, junctions, known)?;
        junction = Some((index, link.i32("PatternNodeIndex")?));
    }
    Ok(Node {
        connections,
        junction,
    })
}

/// Where a pattern is in `junctions`, adding it if it is new. The first to name a pattern holds
/// it; the others refer to it.
fn junction_index(
    pattern: View,
    junctions: &mut Vec<Junction>,
    known: &mut HashMap<u32, usize>,
) -> Result<usize, Error> {
    if let Some(&index) = known.get(&pattern.id()) {
        return Ok(index);
    }
    junctions.push(read_junction(pattern)?);
    known.insert(pattern.id(), junctions.len() - 1);
    Ok(junctions.len() - 1)
}

fn read_junction(pattern: View) -> Result<Junction, Error> {
    Ok(Junction {
        kind: short_class(pattern).to_owned(),
        state: pattern.find_text("State").unwrap_or_default().to_owned(),
        manual: pattern.flag("Manual"),
        transition_time: pattern.find_f32("TransitionTime").unwrap_or(0.0),
        entities: pattern
            .objects("REntity")
            .map(Entity::read)
            .collect::<Result<_, _>>()?,
    })
}

fn short_class(view: View<'_>) -> &str {
    let class = view.class();
    class.strip_prefix("Network::").unwrap_or(class)
}

pub(crate) fn read_property(property: View) -> Result<Property, Error> {
    let class = short_class(property);
    // Most properties keep their value in an object of its own.
    let value = || property.object("Property");
    let text = |field| Ok::<_, Error>(value()?.text(field)?.to_owned());
    let kind = match class {
        "cTrackNetworkSpeedLimit" => PropertyKind::SpeedLimit {
            primary: value()?.i32("Primary")?,
            secondary: value()?.i32("Secondary")?,
        },
        "cSectionGenericProperties" => PropertyKind::Section {
            blueprint: BlueprintId::find(property, "BlueprintID"),
            secondary: BlueprintId::find(property, "SecondaryBlueprintID"),
            electrification: BlueprintId::find(property, "ElectrificationBlueprintID"),
            scale: property.find_f32("LoftScaleFactor").unwrap_or(1.0),
        },
        "cTrackNetworkElectrification" => PropertyKind::Electrification(text("Electrification")?),
        "cTrackNetworkLineType" => PropertyKind::LineType(text("LineType")?),
        "cTrackNetworkLineDirection" => PropertyKind::LineDirection(text("LineDirection")?),
        "cTrackNetworkTrackRule" => {
            PropertyKind::TrackRule(BlueprintId::find(value()?, "TrackRule"))
        }
        "cTrackNetworkTrackBedRumble" => {
            PropertyKind::Rumble(BlueprintId::find(value()?, "TrackBedRumble"))
        }
        "cTrackNetworkSpecialCollision" => {
            PropertyKind::SpecialCollision(text("SpecialCollision")?)
        }
        "cTrackNetworkRideQuality" => PropertyKind::RideQuality(value()?.f32("LineUnevenness")?),
        "cPlatformDescriptorProperty" => PropertyKind::Platform(PlatformDescriptor::read(property)),
        _ => match property.find("Entity") {
            Some(entity) => PropertyKind::Item {
                class: class
                    .trim_start_matches('c')
                    .trim_end_matches("Property")
                    .to_owned(),
                entity: Box::new(Entity::read(entity)?),
                link: property.find_i32("Index"),
                label: entity.objects("Component").find_map(|component| {
                    let named = [
                        ("cTrackMarkerComponent", "DisplayName"),
                        ("cTransferPointComponent", "DisplayName"),
                        ("cStoppingPointComponent", "UniqueName"),
                    ];
                    let class = component.class();
                    let (_, field) = named.iter().find(|(name, _)| class.ends_with(name))?;
                    component.find_text(field).map(str::to_owned)
                }),
                title: entity
                    .objects("Component")
                    .find_map(|part| {
                        let fields = ["LocalisedDisplayName", "LocalisedName"];
                        let field = fields.iter().find(|&&field| part.find(field).is_some())?;
                        Some(Box::new(LocalisedText::read(part, field)))
                    })
                    .unwrap_or_default(),
                distance: entity
                    .objects("Component")
                    .find(|component| component.class().ends_with("cMilepostComponent"))
                    .and_then(|milepost| {
                        let number = milepost.find_i32("Distance");
                        number.or_else(|| Some(milepost.find_f32("Distance")? as i32))
                    }),
                wait_time: entity
                    .objects("Component")
                    .find(|component| component.class().ends_with("cTrackMarkerComponent"))
                    .and_then(|marker| marker.find_i32("WaitTime"))
                    .unwrap_or(0),
                forward: property
                    .find("_direction")
                    .and_then(|direction| direction.find_text("_dir"))
                    != Some("backwards"),
                signal: crate::signal::read_data(entity).map(Box::new),
            },
            None => PropertyKind::Other(class.to_owned()),
        },
    };
    let (from, to) = match property.find_f32("_offset") {
        Some(offset) => (offset, offset),
        None => (property.f32("_start")?, property.f32("_end")?),
    };
    Ok(Property { from, to, kind })
}

fn read_curves(container: View) -> Result<Vec<Curve>, Error> {
    container.objects("Curve").map(read_curve).collect()
}

fn read_curve(curve: View) -> Result<Curve, Error> {
    let shape = match curve.class() {
        "cCurveStraight" => CurveShape::Straight,
        "cCurveArc" => CurveShape::Arc {
            curvature: curve.f32("Curvature")?,
            sign: curve.f32("CurveSign")?,
        },
        "cCurveEasement" => CurveShape::Easement {
            sharpness: curve.f32("Sharpness")?,
            offset: curve.f32("Offset")?,
            l0: curve.f32("L0")?,
            curve_sign: curve.f32("CurveSign")?,
            traversal_sign: curve.f32("TraversalSign")?,
            l0_offset: curve.floats("L0Offset")?,
            l0_tangent: curve.floats("L0Tangent")?,
        },
        "cCurveCatenary" => CurveShape::Catenary {
            scale: curve.f32("CurveScale")?,
            start_offsets: [curve.floats("StartOffsetA")?, curve.floats("StartOffsetB")?],
            end_offsets: [curve.floats("EndOffsetA")?, curve.floats("EndOffsetB")?],
        },
        other => {
            return Err(Error::Unknown {
                field: "curve",
                value: other.to_owned(),
            });
        }
    };
    Ok(Curve {
        start: Position::read(curve, "StartPos")?,
        direction: curve.floats("StartTangent")?,
        length: curve.f32("Length")?,
        shape,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{entity, far_vector, floats, guid, records};

    fn f(name: &str, value: f32) -> String {
        format!(r#"<{name} d:type="sFloat32">{value}</{name}>"#)
    }

    fn track(ribbons: &str, nodes: &str) -> String {
        records(&format!(
            "<Network-cTrackNetwork><RibbonContainer><Network-cRibbonContainerUnstreamed>\
             <Ribbon>{ribbons}</Ribbon><Node>{nodes}</Node></Network-cRibbonContainerUnstreamed>\
             </RibbonContainer></Network-cTrackNetwork>"
        ))
    }

    fn ribbon(more: &str) -> String {
        format!(
            "<Network-cTrackRibbon><RibbonID>{}</RibbonID>{}{more}</Network-cTrackRibbon>",
            guid(1),
            f("_length", 100.0)
        )
    }

    #[test]
    fn ribbons_and_properties() {
        let signal = |entity: &str, index: i32| {
            format!(
                r#"<Network-cSignalProperty><Entity>{entity}</Entity>{}
                <Index d:type="sInt32">{index}</Index></Network-cSignalProperty>"#,
                f("_offset", 25.0)
            )
        };
        let properties = format!(
            r#"<Network-cTrackNetworkSpeedLimit>{}{}<Property><v>
            <Primary d:type="sInt32">60</Primary><Secondary d:type="sInt32">40</Secondary>
            </v></Property></Network-cTrackNetworkSpeedLimit>{}{}
            <Network-cNewProperty>{}{}</Network-cNewProperty>"#,
            f("_start", 0.0),
            f("_end", 50.0),
            signal(&entity(""), 0),
            signal(r#"<cOwnedEntity d:type="ref">99</cOwnedEntity>"#, 1),
            f("_start", 0.0),
            f("_end", 100.0),
        );
        let xml = track(
            &ribbon(&format!(
                "<Height><Network-iRibbon-cHeight>{}{}</Network-iRibbon-cHeight></Height>
                <Properties><Network-cPropertyContainer><Property>{properties}</Property>
                </Network-cPropertyContainer></Properties>",
                f("_position", 10.0),
                f("_height", 3.0)
            )),
            "",
        );
        let network = read_network(xml.as_bytes()).unwrap();
        let ribbon = &network.ribbons[0];
        assert_eq!(ribbon.length, 100.0);
        assert_eq!(
            ribbon.heights,
            [HeightPoint {
                at: 10.0,
                height: 3.0
            }]
        );
        let [limit, first, second, other] = &ribbon.properties[..] else {
            panic!()
        };
        assert_eq!((limit.from, limit.to), (0.0, 50.0));
        assert_eq!(
            limit.kind,
            PropertyKind::SpeedLimit {
                primary: 60,
                secondary: 40
            }
        );
        assert_eq!((first.from, first.to), (25.0, 25.0));
        for (property, index) in [(first, 0), (second, 1)] {
            let PropertyKind::Item {
                class,
                entity,
                link,
                ..
            } = &property.kind
            else {
                panic!()
            };
            assert_eq!((class.as_str(), *link), ("Signal", Some(index)));
            assert_eq!(entity.id, Guid([5, 0]));
        }
        assert_eq!(other.kind, PropertyKind::Other("cNewProperty".into()));
    }

    fn node(end: f32, pattern: &str) -> String {
        format!(
            r#"<Network-cTrackNode><Connection><Network-sRConnection><_id>{}</_id>
            <_end><Network-cNormFloat>{}</Network-cNormFloat></_end></Network-sRConnection>
            </Connection><PatternRef><Network-cTrackNode-sPatternRef><Pattern>{pattern}</Pattern>
            <PatternNodeIndex d:type="sInt32">2</PatternNodeIndex>
            </Network-cTrackNode-sPatternRef></PatternRef></Network-cTrackNode>"#,
            guid(1),
            f("Position", end)
        )
    }

    #[test]
    fn nodes_share_junctions() {
        let pattern = r#"<Network-cTurnoutPattern d:id="4"><State>turnOutState</State>
            <Manual d:type="bool">1</Manual></Network-cTurnoutPattern>"#;
        let nodes = [
            node(0.00003, pattern),
            node(
                1.0,
                r#"<Network-cTurnoutPattern d:type="ref">4</Network-cTurnoutPattern>"#,
            ),
            node(1.0, "<d:nil/>"),
        ];
        let network = read_network(track("", &nodes.concat()).as_bytes()).unwrap();
        assert_eq!(network.nodes[0].connections[0].end, End::Start);
        assert_eq!(network.nodes[1].connections[0].end, End::Finish);
        let junctions: Vec<_> = network.nodes.iter().map(|node| node.junction).collect();
        assert_eq!(junctions, [Some((0, 2)), Some((0, 2)), None]);
        assert_eq!(network.junctions.len(), 1);
        assert_eq!(network.junctions[0].kind, "cTurnoutPattern");
        assert!(network.junctions[0].manual);

        let halfway = track("", &node(0.5, "<d:nil/>"));
        assert!(matches!(
            read_network(halfway.as_bytes()),
            Err(Error::Unknown { .. })
        ));
    }

    #[test]
    fn road_junctions_are_read_from_the_ribbons() {
        let arm = |pattern: &str| {
            ribbon(&format!(
                "<FixedPatternRef><Network-cNetworkRibbon-sFixedPatternRef>
                <FixedPattern>{pattern}</FixedPattern>
                </Network-cNetworkRibbon-sFixedPatternRef></FixedPatternRef>"
            ))
        };
        let pattern = format!(
            r#"<Network-cRoadTPattern d:id="7"><REntity>{}</REntity></Network-cRoadTPattern>"#,
            entity("")
        );
        let shared = r#"<Network-cRoadTPattern d:type="ref">7</Network-cRoadTPattern>"#;
        let ribbons = arm(&pattern) + &arm(shared) + &arm(shared) + &arm("<d:nil/>");
        let network = read_network(track(&ribbons, "").as_bytes()).unwrap();
        assert_eq!(network.ribbons.len(), 4);
        let [junction] = &network.junctions[..] else {
            panic!()
        };
        assert_eq!(junction.kind, "cRoadTPattern");
        assert_eq!(junction.entities.len(), 1);
        assert_eq!(junction.entities[0].id, Guid([5, 0]));

        let turntable = r#"<Network-cTurntablePattern d:id="8"/>"#;
        let network = read_network(track(&arm(turntable), "").as_bytes()).unwrap();
        assert_eq!(network.junctions, []);
    }

    #[test]
    fn curves() {
        let curve = |class: &str, more: &str| {
            format!(
                "<{class}>{}<StartPos>{}</StartPos>{}{more}</{class}>",
                f("Length", 20.0),
                far_vector([1, -1], [0.5, 1.5]),
                floats("StartTangent", &[0.0, 1.0])
            )
        };
        let tile = |curves: &str| {
            records(&format!(
                "<c><RibbonID><id><RibbonID>{}</RibbonID></id></RibbonID><Curve>{curves}</Curve></c>",
                guid(1)
            ))
        };
        let arc = format!("{}{}", f("Curvature", 0.01), f("CurveSign", -1.0));
        let xml = tile(&(curve("cCurveStraight", "") + &curve("cCurveArc", &arc)));
        let ribbons = read_curve_tile(xml.as_bytes()).unwrap();
        let [(id, curves)] = &ribbons[..] else {
            panic!()
        };
        assert_eq!(*id, Guid([1, 0]));
        assert_eq!(curves[0].shape, CurveShape::Straight);
        assert_eq!(curves[0].start.metres(), [1024.5, -1022.5]);
        assert_eq!(curves[0].direction, [0.0, 1.0]);
        assert_eq!(
            curves[1].shape,
            CurveShape::Arc {
                curvature: 0.01,
                sign: -1.0
            }
        );
        assert!(read_curve_tile(tile(&curve("cCurveKnot", "")).as_bytes()).is_err());
    }
}

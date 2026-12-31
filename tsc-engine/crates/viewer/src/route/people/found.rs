//! Reading the platforms of a tile: their line, their people and what stands on them.

use glam::Vec2;
use passengers::{Character, Ground, LinePoint, Obstacle, Setup};
use world::{Gate, PlatformCharacters, PlatformPeople, SectionBlueprint, Solid};

use super::*;
use crate::scenery::Figure;

/// A platform as the route has it.
pub(super) struct Found {
    pub ribbon: Ribbon,
    /// The start of its line.
    pub origin: DVec3,
    pub setup: Setup,
    /// What each of its characters is drawn with.
    pub figures: Vec<Arc<Figure>>,
    /// The sound control of its crowd. Empty for none.
    pub sound: String,
}

impl Source {
    /// The platforms with people whose lofts are kept in this tile.
    pub(super) fn platforms(&self, tile: Tile) -> Vec<Found> {
        let lofts = self.route.lofts(tile);
        let lofts = lofts.inspect_err(|error| eprintln!("{error}"));
        let ribbons = lofts.map_or_else(|_| Vec::new(), |network| network.ribbons);
        let mut figures = HashMap::new();
        let mut scenery = None;
        let ribbons = ribbons.into_iter();
        ribbons
            .filter_map(|ribbon| {
                let (people, scale) = self.people_of(&ribbon)?;
                let scenery = scenery.get_or_insert_with(|| self.scenery_round(tile));
                self.platform(ribbon, &people, scale, &mut figures, scenery)
            })
            .collect()
    }

    /// Who a loft is for, if it is a platform, and how much wider than its section it is.
    fn people_of(&self, loft: &Ribbon) -> Option<(PlatformPeople, f32)> {
        let library = self.loader.library();
        let mut sections = loft.properties.iter().filter_map(|one| match &one.kind {
            PropertyKind::Section {
                blueprint, scale, ..
            } => Some((blueprint.as_ref()?, *scale)),
            _ => None,
        });
        sections.find_map(|(id, scale)| {
            let bytes = library.read_blueprint(&id.provider, &id.product, &id.path)?;
            let section = SectionBlueprint::read(&bytes.ok()?).ok()?;
            Some((section.people?, scale))
        })
    }

    /// The objects that may stand on the platforms of a tile.
    fn scenery_round(&self, [x, z]: Tile) -> Vec<Entity> {
        let around = (-1..=1).flat_map(|east| (-1..=1).map(move |north| [x + east, z + north]));
        let tiles = around.filter_map(|tile| self.route.scenery(tile).ok());
        tiles.flatten().collect()
    }

    fn platform(
        &self,
        ribbon: Ribbon,
        people: &PlatformPeople,
        scale: f32,
        figures: &mut HashMap<BlueprintId, Option<Arc<Figure>>>,
        scenery: &[Entity],
    ) -> Option<Found> {
        let library = self.loader.library();
        let read = |id: &BlueprintId| {
            library
                .read_blueprint(&id.provider, &id.product, &id.path)?
                .ok()
        };
        let list = PlatformCharacters::read(&read(&people.characters)?);
        let list = list
            .inspect_err(|error| eprintln!("{}: {error}", people.characters.path))
            .ok()?;
        let made = list.characters.iter().filter_map(|one| {
            let figure = figures.entry(one.blueprint.clone());
            let figure = figure.or_insert_with(|| self.loader.figure(&one.blueprint).map(Arc::new));
            let figure = figure.clone()?;
            let character = Character {
                share: one.share,
                walk_speed: one.walk_speed,
                seasons: one.seasons,
                in_dry: one.in_dry,
                in_rain: one.in_rain,
                waits: figure.waits(),
            };
            Some((character, figure))
        });
        let (characters, figures) = made.unzip();

        let (origin, line) = line_of(&ribbon)?;
        let local = |[x, z]: [f64; 2]| Vec2::new((x - origin.x) as f32, (z - origin.z) as f32);
        let described = ribbon.properties.iter().find_map(|one| match &one.kind {
            PropertyKind::Platform(described) => Some(described),
            _ => None,
        });
        let edges = described.map_or(&[][..], |of| &of.edges);
        let edges: Vec<Vec2> = edges.iter().copied().map(Vec2::from).collect();
        let gates = gates(&ribbon, read);
        let of_kind = |kinds: &[Gate]| {
            let gates = gates.iter().filter(|(gate, _)| kinds.contains(gate));
            gates.map(|(_, place)| local(*place)).collect()
        };
        let width = people.width * scale;
        let setup = Setup {
            ground: Ground::new(
                line.clone(),
                width,
                &edges,
                solids(&line, origin, [width, people.height], scenery, read),
            ),
            width,
            characters,
            density: described.map_or(list.density, |of| of.density.clone()),
            entrances: people.entrances,
            waiting: people.waiting,
            exits: people.exits,
            ways_in: of_kind(&[Gate::Entry, Gate::Both]),
            ways_out: of_kind(&[Gate::Exit, Gate::Both]),
            interests: of_kind(&[Gate::Interest]),
            loading_time: people.loading_time,
        };
        Some(Found {
            origin,
            setup,
            figures,
            ribbon,
            sound: list.sound,
        })
    }
}

/// The start of a loft's line, and points every metre along it from there.
fn line_of(ribbon: &Ribbon) -> Option<(DVec3, Vec<LinePoint>)> {
    let start = world::point_at(&ribbon.curves, &ribbon.heights, 0.0)?;
    let origin = DVec3::from(start.position);
    let points = world::spaced_points(&ribbon.curves, &ribbon.heights, [0.0, f32::INFINITY], 1.0);
    let line = points.into_iter().map(|point| {
        let away = (DVec3::from(point.position) - origin).as_vec3();
        LinePoint {
            at: point.at,
            place: Vec2::new(away.x, away.z),
            height: away.y,
            ahead: Vec2::from(point.direction),
        }
    });
    let line: Vec<_> = line.collect();
    (line.len() > 1).then_some((origin, line))
}

/// The gates on a loft, and where they stand, X and Z.
fn gates(ribbon: &Ribbon, read: impl Fn(&BlueprintId) -> Option<Vec<u8>>) -> Vec<(Gate, [f64; 2])> {
    let items = ribbon.properties.iter().filter_map(|one| match &one.kind {
        PropertyKind::Item { class, entity, .. } if class == "PlatformGate" => {
            Some((one.from, entity))
        }
        _ => None,
    });
    let gates = items.filter_map(|(at, entity)| {
        let gate = Gate::read(&read(entity.blueprint.as_ref()?)?)?;
        let place = match &entity.placement {
            Some(placement) => placement.position.metres(),
            None => {
                let point = world::point_at(&ribbon.curves, &ribbon.heights, at)?;
                [point.position[0], point.position[2]]
            }
        };
        Some((gate, place))
    });
    gates.collect()
}

/// What stands on a platform, of the scenery round it.
fn solids(
    line: &[LinePoint],
    origin: DVec3,
    [width, thick]: [f32; 2],
    scenery: &[Entity],
    read: impl Fn(&BlueprintId) -> Option<Vec<u8>>,
) -> Vec<Obstacle> {
    /// Metres from the line of the furthest object that is looked at.
    const FAR: f32 = 50.0;
    let mut known = HashMap::new();
    let mut found = Vec::new();
    for entity in scenery {
        let (Some(placement), Some(id)) = (&entity.placement, &entity.blueprint) else {
            continue;
        };
        let [x, z] = placement.position.metres();
        let place = Vec2::new((x - origin.x) as f32, (z - origin.z) as f32);
        let spare = entity
            .volume
            .map_or(0.0, |[across, _, along]| across + along);
        let away = line.iter().map(|point| point.place.distance(place));
        let away = away.fold(f32::INFINITY, f32::min);
        if away > FAR + spare {
            continue;
        }
        let solid: &Solid = known.entry(id.clone()).or_insert_with(|| {
            let solid = read(id).and_then(|bytes| Solid::read(&bytes).ok());
            solid.unwrap_or_default()
        });
        // Against the start of the platform, also where it slopes.
        let above = placement.height - origin.y as f32;
        let axes = Mat3::from_cols_array_2d(&placement.axes);
        found.extend(
            obstacles(solid, entity.volume, [above, away], [width, thick]).map(|(middle, half)| {
                let flat = |axis: Vec3| Vec2::new(axis.x, axis.z);
                Some(Obstacle {
                    middle: place + flat(axes * middle),
                    along: flat(axes.x_axis).try_normalize()?,
                    half,
                    origin: place,
                })
            }),
        );
    }
    found.into_iter().flatten().collect()
}

/// The rectangles of an object that are in the way on a platform: their middles from the object
/// and half their sides. The object is `above` the platform's start and `away` from its line, and
/// the platform `width` across and `thick`. `size` is that of this very volume.
fn obstacles(
    solid: &Solid,
    size: Option<[f32; 3]>,
    [above, away]: [f32; 2],
    [width, thick]: [f32; 2],
) -> impl Iterator<Item = (Vec3, Vec2)> {
    /// Metres above the platform up to which an object stands on it.
    const ABOVE: f32 = 2.5;
    let boxes = solid.boxes.iter().filter(move |one| {
        let [across, _, along] = one.size;
        (-thick..=ABOVE).contains(&above) && away <= (across.max(along) + width) / 2.0
    });
    // As in the original, a box that is turned within its object counts as straight.
    let boxes = boxes.map(|one| {
        let matrix = Mat4::from_cols_array(&one.matrix);
        (matrix.w_axis.truncate(), one.size)
    });
    // A volume counts however far below the platform it is.
    let volume = solid.volume.map(|usual| size.unwrap_or(usual));
    let volume = volume.filter(move |[_, high, _]| above < high / 2.0);
    let all = boxes.chain(volume.map(|size| (Vec3::ZERO, size)));
    all.filter(|(_, [across, _, along])| *across > 0.0 && *along > 0.0)
        .map(|(middle, [across, _, along])| (middle, Vec2::new(across, along) / 2.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use world::CollisionBox;

    const PLATFORM: [f32; 2] = [4.0, 1.0];

    fn count(solid: &Solid, size: Option<[f32; 3]>, above: f32, away: f32) -> usize {
        obstacles(solid, size, [above, away], PLATFORM).count()
    }

    #[test]
    fn boxes_count_near_the_platforms_top() {
        let bench = CollisionBox {
            size: [2.0, 1.0, 1.0],
            matrix: Mat4::from_translation(Vec3::X).to_cols_array(),
        };
        let bench = Solid {
            boxes: vec![bench],
            volume: None,
        };
        let found: Vec<_> = obstacles(&bench, None, [0.0, 1.0], PLATFORM).collect();
        assert_eq!(found, [(Vec3::X, Vec2::new(1.0, 0.5))]);
        let counts = [(2.4, 1.0), (2.6, 1.0), (-0.9, 1.0), (-1.1, 1.0), (0.0, 3.1)]
            .map(|(above, away)| count(&bench, None, above, away));
        assert_eq!(counts, [1, 0, 1, 0, 0]);
    }

    #[test]
    fn a_volume_counts_unless_it_is_above_the_platform() {
        let volume = Solid {
            boxes: Vec::new(),
            volume: Some([5.0; 3]),
        };
        let found: Vec<_> = obstacles(&volume, None, [2.4, 1.0], PLATFORM).collect();
        assert_eq!(found, [(Vec3::ZERO, Vec2::splat(2.5))]);
        // The size the route gives it is used instead.
        let low = Some([1.0, 2.0, 3.0]);
        let found: Vec<_> = obstacles(&volume, low, [0.9, 1.0], PLATFORM).collect();
        assert_eq!(found, [(Vec3::ZERO, Vec2::new(0.5, 1.5))]);
        assert_eq!(count(&volume, low, 1.1, 1.0), 0);
        assert_eq!(count(&volume, low, -20.0, 1.0), 1);
        // What is not a volume takes no size from the route.
        assert_eq!(count(&Solid::default(), low, 0.0, 1.0), 0);
    }
}

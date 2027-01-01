//! What an object of a blueprint holds: its parts, where they are, their animations and sounds.

use script::LightDefaults;

use super::*;

/// How deep children are looked for: a blueprint may hold itself.
const DEEPEST: usize = 8;

const IDENTITY: [f32; 16] = [
    1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
];

/// What the objects of one blueprint share.
pub(super) struct Contents {
    /// Itself and everything it holds, each part before what is in it.
    pub parts: Rc<[Part]>,
    pub animations: Vec<(PartId, String, Arc<Animation>)>,
    /// One per part.
    spots: Vec<Spot>,
    sounds: Vec<Sound>,
}

/// Where a part is in its object.
#[derive(Clone)]
struct Spot {
    /// The object's direct child it is in, or is, and that child's matrix.
    mount: Option<(usize, [f32; 16])>,
    /// From the part to that child.
    to_mount: [f32; 16],
}

/// A part that is a sound component.
struct Sound {
    /// Its number among the parts.
    part: usize,
    proxy: String,
    place: SoundPlace,
}

impl Spot {
    /// Where it is on this `entity`, metres from the route's origin: X, height, Z.
    fn placed(&self, entity: &Entity) -> [f64; 3] {
        let Some(placement) = &entity.placement else {
            return [0.0; 3];
        };
        // The route's adjustment is in the direct child's own frame, so it comes before the
        // blueprint's matrix (IDA `cEntityContainer::UpdateChildMatrices` 0x1806f6350).
        let local = self.mount.map_or([0.0; 3], |(slot, mount)| {
            let origin = [self.to_mount[12], self.to_mount[13], self.to_mount[14]];
            let adjusted = match entity.child_matrices.get(slot) {
                Some(matrix) => through(matrix, origin),
                None => origin,
            };
            through(&mount, adjusted)
        });
        let [east, north] = placement.position.metres();
        let mut position = [east, f64::from(placement.height), north];
        for (axis, along) in local.into_iter().enumerate() {
            // The object's scale is for its own model only.
            for (at, direction) in position.iter_mut().zip(placement.axes[axis]) {
                *at += f64::from(direction * along);
            }
        }
        position
    }
}

/// A point through a matrix stored by column.
fn through(m: &[f32; 16], [x, y, z]: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|i| m[i] * x + m[4 + i] * y + m[8 + i] * z + m[12 + i])
}

/// The matrix that is `inner` and then `outer`.
fn product(outer: &[f32; 16], inner: &[f32; 16]) -> [f32; 16] {
    std::array::from_fn(|at| {
        let (column, row) = (at / 4, at % 4);
        (0..4)
            .map(|k| outer[4 * k + row] * inner[4 * column + k])
            .sum()
    })
}

impl Contents {
    pub fn read(library: &Library, id: &BlueprintId, object: &ObjectBlueprint) -> Self {
        let mut found = Found::default();
        let spot = Spot {
            mount: None,
            to_mount: IDENTITY,
        };
        found.add(library, Part::default(), &spot, (id, object), DEEPEST);
        Self {
            parts: found.parts.into(),
            animations: found.animations,
            spots: found.spots,
            sounds: found.sounds,
        }
    }

    /// Where each part is on this `entity`.
    pub fn positions(&self, entity: &Entity) -> Vec<[f64; 3]> {
        self.spots.iter().map(|spot| spot.placed(entity)).collect()
    }

    /// The sounds of this `entity`; none if it is nowhere.
    pub fn sounds(&self, entity: &Entity) -> impl Iterator<Item = PlacedSound> {
        let sounds = self.sounds.iter().filter(|_| entity.placement.is_some());
        sounds.map(|sound| PlacedSound {
            object: entity.id,
            part: self.parts[sound.part].id.clone(),
            proxy: sound.proxy.clone(),
            place: sound.place,
            position: self.spots[sound.part].placed(entity),
        })
    }
}

/// The colour, range and cone a light's blueprint gives it.
pub fn light_defaults(light: &world::LightSpec) -> LightDefaults {
    LightDefaults {
        cone: match light.shape {
            world::LightShape::Spot { outer, inner } => Some([outer, inner]),
            world::LightShape::Point => None,
        },
        colour: light.colour,
        range: light.radius,
        day_night: light.day_night,
    }
}

#[derive(Default)]
struct Found {
    parts: Vec<Part>,
    animations: Vec<(PartId, String, Arc<Animation>)>,
    spots: Vec<Spot>,
    sounds: Vec<Sound>,
}

impl Found {
    fn add(
        &mut self,
        library: &Library,
        part: Part,
        spot: &Spot,
        (own, object): (&BlueprintId, &ObjectBlueprint),
        depth: usize,
    ) {
        for (name, path) in &object.named_animations {
            match library.read_animation(path) {
                Some(Ok(animation)) => {
                    let animation = (part.id.clone(), name.clone(), Arc::new(animation));
                    self.animations.push(animation);
                }
                Some(Err(error)) => eprintln!("animation {path}: {error}"),
                None => {}
            }
        }
        let id = part.id.clone();
        self.spots.push(spot.clone());
        self.parts.push(Part {
            model: object.geometry.is_some(),
            light: object.light.as_ref().map(light_defaults),
            ..part
        });
        let installed = |id: &BlueprintId| {
            let file = library.find_blueprint(&id.provider, &id.product, &id.path);
            file.is_some()
        };
        for (slot, child) in object.made_children(own, installed) {
            let part = Part {
                id: id.iter().copied().chain([slot]).collect(),
                name: child.name.clone(),
                ..Part::default()
            };
            let spot = match spot.mount {
                None => Spot {
                    mount: Some((slot, child.matrix)),
                    to_mount: IDENTITY,
                },
                Some(_) => Spot {
                    to_mount: product(&spot.to_mount, &child.matrix),
                    ..*spot
                },
            };
            let id = &child.blueprint;
            let bytes = (depth > 0)
                .then(|| library.read_blueprint(&id.provider, &id.product, &id.path))
                .flatten()
                .and_then(Result::ok);
            let sound = bytes
                .as_ref()
                .and_then(|bytes| world::read_sound_blueprint(bytes).ok().flatten());
            if let Some(sound) = sound {
                self.sounds.push(Sound {
                    part: self.parts.len(),
                    proxy: sound.proxy,
                    place: sound.place,
                });
                self.spots.push(spot);
                self.parts.push(Part {
                    sound: true,
                    ..part
                });
                continue;
            }
            match bytes.and_then(|bytes| ObjectBlueprint::read(&bytes).ok()) {
                Some(object) => self.add(library, part, &spot, (id, &object), depth - 1),
                None => {
                    self.spots.push(spot);
                    self.parts.push(part);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use world::{Placement, Position};

    #[test]
    fn a_part_stands_where_its_child_of_the_turned_object_is() {
        let mut mount = [0.0; 16];
        // A blueprint that turns the child a quarter way and puts it 2 m along X.
        (mount[2], mount[5], mount[8], mount[12], mount[15]) = (-1.0, 1.0, 1.0, 2.0, 1.0);
        let mut moved = IDENTITY;
        moved[12] = 3.0;
        let entity = Entity {
            id: Guid::default(),
            name: String::new(),
            blueprint: None,
            reskin: None,
            placement: Some(Placement {
                position: Position {
                    tile: [1, 0],
                    offset: [10.0, 20.0],
                },
                height: 5.0,
                axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
                scale: [2.0; 3],
            }),
            child_matrices: vec![moved],
            saved_light: None,
            planting: None,
            volume: None,
            darkness: None,
            tunnel: None,
            palettes: None,
            water: None,
        };
        let mut spot = Spot {
            mount: Some((0, mount)),
            to_mount: IDENTITY,
        };
        assert_eq!(spot.placed(&entity), [1036.0, 5.0, 17.0]);
        // A child of that child, 4 m up and turned the same way, then its own, 1 m along X.
        let mut raised = mount;
        (raised[12], raised[13]) = (0.0, 4.0);
        let mut along = IDENTITY;
        along[12] = 1.0;
        spot.to_mount = product(&raised, &along);
        assert_eq!(spot.placed(&entity), [1035.0, 9.0, 17.0]);
        spot.mount = None;
        assert_eq!(spot.placed(&entity), [1034.0, 5.0, 20.0]);
    }
}

//! Making the signals of a route from its track network and their blueprints.

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use assets::{Animation, Library};
use world::{
    BlueprintId, CrossingBlueprint, Entity, Guid, Network, ObjectBlueprint, PropertyKind,
    SignalBlueprint, SignalData, SoundPlace,
};

use crate::{JunctionEnds, Link, Place, Setup};

/// The signals and level crossings of a route, ready to [load](crate::Signalling::load).
pub struct Setups {
    pub signals: Vec<Setup>,
    pub junctions: JunctionEnds,
    /// The sounds of the level crossings.
    pub sounds: Vec<PlacedSound>,
}

/// A sound component of an object a script runs.
#[derive(Debug, Clone, PartialEq)]
pub struct PlacedSound {
    pub object: Guid,
    /// The child's name, lower case, as `SetParameter` addresses it.
    pub child: String,
    /// The sound control file (`ProxyName`).
    pub proxy: String,
    pub place: SoundPlace,
    /// Metres from the route's origin: X, height, Z.
    pub position: [f64; 3],
}

type Animations = Rc<Vec<(String, String, Arc<Animation>)>>;

/// What the signals of one blueprint share.
struct Kind {
    blueprint: SignalBlueprint,
    animations: Animations,
}

/// One signal as far as the network tells.
struct Placed {
    guid: Guid,
    blueprint: Option<BlueprintId>,
    data: SignalData,
    links: Vec<(usize, Link)>,
}

/// `track_speed` gives the limit on a ribbon at a place along it, m/s.
pub fn read_setups(
    network: &Network,
    library: &Library,
    track_speed: impl Fn(Guid, f32) -> Option<f32>,
) -> Setups {
    let mut placed: Vec<Placed> = Vec::new();
    let mut numbers: HashMap<Guid, usize> = HashMap::new();
    let mut crossings: Vec<(Entity, Vec<Place>)> = Vec::new();
    for ribbon in &network.ribbons {
        for property in &ribbon.properties {
            let PropertyKind::Item {
                class,
                entity,
                link,
                forward,
                signal,
                ..
            } = &property.kind
            else {
                continue;
            };
            if class == "LevelCrossing" {
                let place = Place {
                    ribbon: ribbon.id,
                    at: property.from,
                    forward: *forward,
                };
                match crossings
                    .iter_mut()
                    .find(|(found, _)| found.id == entity.id)
                {
                    Some((_, places)) => places.push(place),
                    None => crossings.push((entity.clone(), vec![place])),
                }
                continue;
            }
            let Some(Ok(link)) = link.map(usize::try_from) else {
                continue;
            };
            if class != "Signal" {
                continue;
            }
            let number = *numbers.entry(entity.id).or_insert_with(|| {
                placed.push(Placed {
                    guid: entity.id,
                    blueprint: entity.blueprint.clone(),
                    data: SignalData::default(),
                    links: Vec::new(),
                });
                placed.len() - 1
            });
            let signal_placed = &mut placed[number];
            if let Some(data) = signal {
                signal_placed.data = (**data).clone();
            }
            let place = Place {
                ribbon: ribbon.id,
                at: property.from,
                forward: *forward,
            };
            signal_placed.links.push((
                link,
                Link {
                    place: Some(place),
                    record: world::LinkData::default(),
                    track_speed: track_speed(ribbon.id, property.from),
                    track_raw: None,
                },
            ));
        }
    }

    let mut kinds: HashMap<BlueprintId, Option<Rc<Kind>>> = HashMap::new();
    let mut signals: Vec<Setup> = placed
        .into_iter()
        .filter_map(|placed| {
            let id = placed.blueprint?;
            let kind = kinds
                .entry(id.clone())
                .or_insert_with(|| read_kind(library, &id).map(Rc::new))
                .clone()?;
            let blueprint = &kind.blueprint;
            // A route may hold links the blueprint no longer has.
            let most = placed.links.iter().map(|&(link, _)| link + 1).max();
            let count = (blueprint.links as usize).max(most.unwrap_or(0).min(64));
            let mut links = vec![Link::default(); count];
            for (index, link) in placed.links {
                if let Some(slot) = links.get_mut(index) {
                    *slot = link;
                }
            }
            for (link, record) in links.iter_mut().skip(1).zip(&placed.data.links) {
                link.record = record.clone();
            }
            Some(Setup {
                id: world::signal_name(&placed.data),
                plate: placed.data.plate(),
                guid: placed.guid,
                links,
                stopping: blueprint.stopping,
                junction_type: blueprint.junction_type,
                control_mode: blueprint.control_mode,
                current_control_mode: placed.data.control_mode,
                aspect_limiting_speed: placed.data.aspect_limiting_speed,
                client_data: placed.data.client_data,
                script: blueprint.script.clone(),
                animations: kind.animations.as_ref().clone(),
                crossing: Vec::new(),
            })
        })
        .collect();

    let mut kinds: HashMap<BlueprintId, Option<Rc<CrossingKind>>> = HashMap::new();
    let mut sounds = Vec::new();
    signals.extend(crossings.into_iter().filter_map(|(entity, places)| {
        let id = entity.blueprint.clone()?;
        let kind = kinds
            .entry(id.clone())
            .or_insert_with(|| read_crossing(library, &id).map(Rc::new))
            .clone()?;
        sounds.extend(kind.sounds.iter().filter_map(|sound| sound.placed(&entity)));
        Some(Setup {
            id: entity.id.to_string(),
            guid: entity.id,
            script: kind.script.clone(),
            animations: kind.animations.as_ref().clone(),
            crossing: places,
            ..Setup::default()
        })
    }));

    let mut junctions: JunctionEnds = vec![Vec::new(); network.junctions.len()];
    for node in &network.nodes {
        if let Some((junction, _)) = node.junction
            && let Some(ends) = junctions.get_mut(junction)
        {
            ends.extend(node.connections.iter().map(|c| (c.ribbon, c.end)));
        }
    }
    Setups {
        signals,
        junctions,
        sounds,
    }
}

/// What the crossings of one blueprint share.
struct CrossingKind {
    script: Option<String>,
    animations: Animations,
    sounds: Vec<KindSound>,
}

/// A sound child of a blueprint.
struct KindSound {
    /// Which child it is, for the route's adjustment of it.
    index: usize,
    child: String,
    proxy: String,
    place: SoundPlace,
    matrix: [f32; 16],
}

impl KindSound {
    /// Where it is on this `entity`. `None` for an entity that is nowhere.
    fn placed(&self, entity: &Entity) -> Option<PlacedSound> {
        let placement = entity.placement?;
        // The route's adjustment is in the child's own frame: its origin goes through that
        // first, then through the blueprint's matrix. Both are stored by column.
        let [x, y, z] = entity
            .child_matrices
            .get(self.index)
            .map_or([0.0; 3], |m| [m[12], m[13], m[14]]);
        let m = &self.matrix;
        let local: [f32; 3] =
            std::array::from_fn(|i| m[i] * x + m[4 + i] * y + m[8 + i] * z + m[12 + i]);
        let [east, north] = placement.position.metres();
        let mut position = [east, f64::from(placement.height), north];
        for (axis, along) in local.into_iter().enumerate() {
            let step = along * placement.scale[axis];
            for (at, direction) in position.iter_mut().zip(placement.axes[axis]) {
                *at += f64::from(direction * step);
            }
        }
        Some(PlacedSound {
            object: entity.id,
            child: self.child.to_lowercase(),
            proxy: self.proxy.clone(),
            place: self.place,
            position,
        })
    }
}

fn read_crossing(library: &Library, id: &BlueprintId) -> Option<CrossingKind> {
    let bytes = library.read_blueprint(&id.provider, &id.product, &id.path)?;
    let blueprint = bytes
        .map_err(|error| error.to_string())
        .and_then(|bytes| CrossingBlueprint::read(&bytes).map_err(|error| error.to_string()))
        .inspect_err(|error| eprintln!("{}: {error}", id.path))
        .ok()??;
    let animations = read_animations(library, &blueprint.object);
    let sounds = read_sounds(library, &blueprint.object);
    Some(CrossingKind {
        script: blueprint.script,
        animations,
        sounds,
    })
}

/// The sound components among an object's children.
fn read_sounds(library: &Library, object: &ObjectBlueprint) -> Vec<KindSound> {
    let children = object.children.iter().enumerate();
    children
        .filter_map(|(index, child)| {
            let id = &child.blueprint;
            let bytes = library
                .read_blueprint(&id.provider, &id.product, &id.path)?
                .ok()?;
            let sound = world::read_sound_blueprint(&bytes).ok().flatten()?;
            Some(KindSound {
                index,
                child: child.name.clone(),
                proxy: sound.proxy,
                place: sound.place,
                matrix: child.matrix,
            })
        })
        .collect()
}

fn read_kind(library: &Library, id: &BlueprintId) -> Option<Kind> {
    let bytes = library.read_blueprint(&id.provider, &id.product, &id.path)?;
    let blueprint = bytes
        .map_err(|error| error.to_string())
        .and_then(|bytes| SignalBlueprint::read(&bytes).map_err(|error| error.to_string()))
        .inspect_err(|error| eprintln!("{}: {error}", id.path))
        .ok()??;
    let animations = read_animations(library, &blueprint.object);
    Some(Kind {
        blueprint,
        animations,
    })
}

/// The animations of an object and of its children.
fn read_animations(library: &Library, object: &ObjectBlueprint) -> Animations {
    let mut animations = Vec::new();
    add_animations(library, "", object, &mut animations);
    for child in &object.children {
        let id = &child.blueprint;
        let read = library
            .read_blueprint(&id.provider, &id.product, &id.path)
            .and_then(Result::ok)
            .and_then(|bytes| ObjectBlueprint::read(&bytes).ok());
        if let Some(object) = read {
            add_animations(library, &child.name, &object, &mut animations);
        }
    }
    Rc::new(animations)
}

fn add_animations(
    library: &Library,
    child: &str,
    object: &ObjectBlueprint,
    animations: &mut Vec<(String, String, Arc<Animation>)>,
) {
    for (name, path) in &object.named_animations {
        match library.read_animation(path) {
            Some(Ok(animation)) => {
                animations.push((child.to_owned(), name.clone(), Arc::new(animation)));
            }
            Some(Err(error)) => eprintln!("animation {path}: {error}"),
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use world::{Placement, Position};

    #[test]
    fn a_sound_stands_where_its_child_of_the_turned_object_is() {
        let mut matrix = [0.0; 16];
        // A blueprint that turns the child a quarter way and puts it 2 m along X.
        (matrix[2], matrix[5], matrix[8], matrix[12], matrix[15]) = (-1.0, 1.0, 1.0, 2.0, 1.0);
        let sound = KindSound {
            index: 0,
            child: "Sound".to_owned(),
            proxy: "bell".to_owned(),
            place: SoundPlace::Ambient,
            matrix,
        };
        let mut moved = [0.0; 16];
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
                scale: [1.0; 3],
            }),
            child_matrices: vec![moved],
            saved_light: None,
        };
        let placed = sound.placed(&entity).unwrap();
        assert_eq!(placed.child, "sound");
        assert_eq!(placed.position, [1036.0, 5.0, 17.0]);
    }
}

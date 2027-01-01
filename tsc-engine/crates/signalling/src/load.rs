//! Making the signals of a route from its track network and their blueprints.

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use assets::{Animation, Library};
use world::{
    BlueprintId, CrossingBlueprint, Entity, Guid, Network, ObjectBlueprint, PropertyKind,
    SignalBlueprint, SignalData, SoundPlace,
};

use crate::{JunctionEnds, Link, Part, PartId, Place, Setup};

mod parts;
use parts::Contents;
pub use parts::light_defaults;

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
    /// Which part of the object it is, as `SetParameter` addresses it.
    pub part: PartId,
    /// The sound control file (`ProxyName`).
    pub proxy: String,
    pub place: SoundPlace,
    /// Metres from the route's origin: X, height, Z.
    pub position: [f64; 3],
}

/// What the signals of one blueprint share.
struct Kind {
    blueprint: SignalBlueprint,
    contents: Contents,
}

/// One signal as far as the network tells.
struct Placed {
    entity: Entity,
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
                    None => crossings.push((Entity::clone(entity), vec![place])),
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
                    entity: Entity::clone(entity),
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
            let id = placed.entity.blueprint.clone()?;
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
                guid: placed.entity.id,
                positions: kind.contents.positions(&placed.entity),
                name: placed.entity.name,
                links,
                stopping: blueprint.stopping,
                junction_type: blueprint.junction_type,
                control_mode: blueprint.control_mode,
                aspect_limiting_speed: placed.data.aspect_limiting_speed,
                client_data: placed.data.client_data,
                script: blueprint.script.clone(),
                animations: kind.contents.animations.clone(),
                parts: kind.contents.parts.clone(),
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
        sounds.extend(kind.contents.sounds(&entity));
        Some(Setup {
            id: entity.id.to_string(),
            guid: entity.id,
            script: kind.script.clone(),
            animations: kind.contents.animations.clone(),
            parts: kind.contents.parts.clone(),
            positions: kind.contents.positions(&entity),
            name: entity.name,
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
    contents: Contents,
}

fn read_crossing(library: &Library, id: &BlueprintId) -> Option<CrossingKind> {
    let bytes = library.read_blueprint(&id.provider, &id.product, &id.path)?;
    let blueprint = bytes
        .map_err(|error| error.to_string())
        .and_then(|bytes| CrossingBlueprint::read(&bytes).map_err(|error| error.to_string()))
        .inspect_err(|error| eprintln!("{}: {error}", id.path))
        .ok()??;
    Some(CrossingKind {
        contents: Contents::read(library, id, &blueprint.object),
        script: blueprint.script,
    })
}

fn read_kind(library: &Library, id: &BlueprintId) -> Option<Kind> {
    let bytes = library.read_blueprint(&id.provider, &id.product, &id.path)?;
    let blueprint = bytes
        .map_err(|error| error.to_string())
        .and_then(|bytes| SignalBlueprint::read(&bytes).map_err(|error| error.to_string()))
        .inspect_err(|error| eprintln!("{}: {error}", id.path))
        .ok()??;
    Some(Kind {
        contents: Contents::read(library, id, &blueprint.object),
        blueprint,
    })
}

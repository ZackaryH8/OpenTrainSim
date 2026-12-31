//! Which track sound blueprint the track has at a place, and what that says about the rail
//! joints and the reverb there (spec: `sound-train.md`, "Track state" and "Reverb").

use std::collections::HashMap;
use std::sync::Arc;

use assets::Library;
use world::{
    BlueprintId, End, Guid, Network, PropertyKind, SectionBlueprint, TrackFollower, TrackGraph,
    TrackSoundBlueprint,
};

use crate::consist_sound::TrackEnd;

/// A blueprint that holds for part of a ribbon.
struct Span {
    from: f32,
    to: f32,
    blueprint: BlueprintId,
}

#[derive(Default)]
struct Ribbon {
    /// The track sound blueprints the route names (`cTrackNetworkTrackBedRumble`).
    rumbles: Vec<Span>,
    /// The track's own blueprints, which name the default.
    sections: Vec<Span>,
}

pub struct TrackSounds {
    library: Arc<Library>,
    ribbons: HashMap<Guid, Ribbon>,
    /// Track blueprints read so far, with the default track sound each names.
    defaults: HashMap<BlueprintId, Option<BlueprintId>>,
    /// Track sound blueprints read so far, each with a number of its own.
    sounds: HashMap<BlueprintId, Option<(u32, TrackSoundBlueprint)>>,
}

fn covering(spans: &[Span], at: f32) -> Option<&BlueprintId> {
    spans
        .iter()
        .find(|span| (span.from..=span.to).contains(&at))
        .map(|span| &span.blueprint)
}

/// A blueprint's file, loose or in a pack's `.ap` archive.
fn read_blueprint(library: &Library, id: &BlueprintId) -> Option<Vec<u8>> {
    library
        .read_blueprint(&id.provider, &id.product, &id.path)?
        .ok()
}

impl TrackSounds {
    pub fn new(library: &Arc<Library>, network: &Network) -> Self {
        let mut ribbons = HashMap::new();
        for ribbon in &network.ribbons {
            let mut spans = Ribbon::default();
            for property in &ribbon.properties {
                let span = |blueprint: &BlueprintId| Span {
                    from: property.from,
                    to: property.to,
                    blueprint: blueprint.clone(),
                };
                match &property.kind {
                    PropertyKind::Rumble(Some(id)) if !id.path.is_empty() => {
                        spans.rumbles.push(span(id));
                    }
                    PropertyKind::Section {
                        blueprint: Some(id),
                        ..
                    } => spans.sections.push(span(id)),
                    _ => {}
                }
            }
            ribbons.insert(ribbon.id, spans);
        }
        Self {
            library: library.clone(),
            ribbons,
            defaults: HashMap::new(),
            sounds: HashMap::new(),
        }
    }

    /// The track where `follower` is.
    pub fn at(&mut self, graph: &TrackGraph, follower: &TrackFollower) -> TrackEnd {
        let Some((number, sound)) = self.sound(follower) else {
            return TrackEnd::default();
        };
        let (near, joint_distance) = (sound.clatter_distance, sound.joint_distance);
        let length = graph.length(follower.ribbon).unwrap_or(0.0);
        let clatter = near > 0.0
            && (follower.at < near && graph.branches_at(follower.ribbon, End::Start)
                || follower.at > length - near && graph.branches_at(follower.ribbon, End::Finish));
        TrackEnd {
            sound: Some(number),
            joint_distance,
            clatter_distance: near,
            clatter,
        }
    }

    /// The reverb the track has where `follower` is. `None` if nothing is known of its sound, and
    /// `Some(None)` if that has no reverb.
    pub fn reverb(&mut self, follower: &TrackFollower) -> Option<Option<BlueprintId>> {
        self.sound(follower).map(|(_, sound)| sound.reverb.clone())
    }

    fn sound(&mut self, follower: &TrackFollower) -> Option<(u32, &TrackSoundBlueprint)> {
        let ribbon = self.ribbons.get(&follower.ribbon)?;
        let library = &self.library;
        let id = match covering(&ribbon.rumbles, follower.at) {
            Some(id) => id.clone(),
            None => {
                let section = covering(&ribbon.sections, follower.at)?;
                self.defaults
                    .entry(section.clone())
                    .or_insert_with(|| {
                        let bytes = read_blueprint(library, section)?;
                        SectionBlueprint::read(&bytes).ok()?.default_rumble
                    })
                    .clone()?
            }
        };
        let number = self.sounds.len() as u32;
        let known = self.sounds.entry(id).or_insert_with_key(|id| {
            let bytes = read_blueprint(library, id)?;
            Some((number, TrackSoundBlueprint::read(&bytes).ok()?))
        });
        known.as_ref().map(|(number, sound)| (*number, sound))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use world::{Layer, Route};

    #[test]
    #[ignore = "needs the game's files"]
    fn installed_routes_have_rail_joints_and_reverbs() {
        let root = world::install_dir().display().to_string();
        let library = Arc::new(Library::new(format!("{root}/Assets")));
        let mut all_jointed = 0;
        let mut reverbs = std::collections::BTreeSet::new();
        let routes = std::fs::read_dir(format!("{root}/Content/Routes")).unwrap();
        for folder in routes.flatten() {
            let Ok(route) = Route::open(folder.path()) else {
                continue;
            };
            let (Ok(network), Ok(_)) = (route.track(), route.tiles(Layer::Track)) else {
                continue;
            };
            let graph = TrackGraph::new(&network);
            let mut sounds = TrackSounds::new(&library, &network);
            let (mut found, mut jointed, mut clattering) = (0, 0, 0);
            for ribbon in &network.ribbons {
                let place = TrackFollower {
                    ribbon: ribbon.id,
                    at: 1.0,
                    forward: true,
                };
                let end = sounds.at(&graph, &place);
                if let Some(Some(reverb)) = sounds.reverb(&place) {
                    let read = read_blueprint(&library, &reverb);
                    let read = read.and_then(|bytes| sound::EaxReverb::read(&bytes));
                    reverbs.insert((reverb.path, read.is_some()));
                }
                found += usize::from(end.sound.is_some());
                jointed += usize::from(end.joint_distance > 0.0);
                clattering += usize::from(end.clatter);
            }
            all_jointed += jointed;
            println!(
                "{}: {} ribbons, {found} with a track sound, {jointed} jointed, {clattering} \
                 starting in a junction's clatter",
                folder.file_name().to_string_lossy(),
                network.ribbons.len()
            );
        }
        println!("reverbs, and whether they can be read: {reverbs:#?}");
        assert!(all_jointed > 0);
        assert!(reverbs.iter().any(|(_, read)| *read));
    }
}

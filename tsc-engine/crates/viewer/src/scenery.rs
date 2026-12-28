//! Turns placed objects into models on the GPU. Everything is loaded once and shared.
//!
//! This file holds the types and the `Loader`. The children: `sounds`, `sections`, `models` and `digits`
//! are parts of the `Loader`, and `crowd` holds all the scenery on screen.

use std::collections::{HashMap, HashSet};
use std::hash::Hash;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use crate::placed_sound::Cycle;
use assets::{Animation, Library, Model, Outline};
use glam::{Mat3, Mat4, Vec3};
use render::{GpuModel, GpuTexture, NodePose, PickMesh, Placement, Uploader};
use signalling::{Look, PlacedSound};
use world::{
    BlueprintId, Clock, Entity, Guid, JunctionProperties, ObjectBlueprint, SectionBlueprint,
    SoundPlace, WireKind,
};

use crate::loader::{Result, set_text};
use crate::route::named_texture_set;

mod crowd;
mod digits;
pub(crate) use digits::clock_texts;
mod models;
mod sections;
mod sounds;
use crowd::*;

/// Which part of an object, as [`signalling::PartId`].
type Slots = Arc<[usize]>;

/// A model in an object.
#[derive(Clone)]
pub struct Part {
    model: Arc<GpuModel>,
    /// Its surfaces, for what can be seen past it.
    surfaces: Arc<PickMesh>,
    to_object: Mat4,
    /// What it plays all the time.
    animation: Option<Arc<Animation>>,
    /// Set if the model shows the time.
    clock: Option<Face>,
    /// Set if a script may write text on it: the model and the blueprint that names its characters.
    text: Option<Arc<(String, Vec<u8>)>>,
    /// Which of the object's children it is in, which of that child's and so on down to its own;
    /// none for the object's own model.
    slots: Slots,
    /// Which child of the object that is, and where the blueprint puts it.
    mount: Option<(usize, Mat4)>,
}

/// What of a clock follows the time.
#[derive(Clone)]
enum Face {
    /// The animations of the hour, minute and second hands, each a whole turn.
    Hands(Arc<Vec<Option<Arc<Animation>>>>),
    Digits(Arc<Digits>),
}

/// A model's path, its blueprint, and the primary and secondary text written on it.
type Written = (String, Vec<u8>, String, String);

/// A digital clock's model before its digits are written.
struct Digits {
    model: Model,
    folder: String,
    primary: HashMap<String, String>,
    secondary: HashMap<String, String>,
}

/// The shapes swept along a ribbon.
pub struct Section {
    pub outlines: Vec<Outline>,
    /// Where its textures are looked for.
    pub folder: String,
    /// What it is built from in junctions. Only track has this.
    pub junction: Option<JunctionKit>,
    /// What its wires are, if it is one.
    pub wire: WireKind,
}

/// Metres between the rails' inner faces.
const STANDARD_GAUGE: f32 = 1.435;

/// The parts of a junction, from the track section blueprint.
pub struct JunctionKit {
    pub properties: JunctionProperties,
    /// From the centre line to the middle of each rail.
    pub half: f32,
    /// One rail, about its own middle.
    pub rail: Vec<Outline>,
    /// Ballast without sleepers.
    pub ballast: Vec<Outline>,
    /// Where the textures of `rail` and `ballast` are looked for.
    pub folder: String,
    /// The surface of a timber, with no shape of its own.
    pub timber: Outline,
    /// Height of the timbers' tops.
    pub timber_top: f32,
}

impl JunctionKit {
    /// `junction` is the cross-section for junctions.
    fn new(properties: JunctionProperties, junction: Vec<Outline>, folder: String) -> Option<Self> {
        let width = properties.rail_width;
        let extent = |outline: &Outline, axis: usize| {
            let points = outline.segments.iter().flat_map(|s| s.points);
            points.fold([f32::MAX, f32::MIN], |[low, high], point| {
                [low.min(point[axis]), high.max(point[axis])]
            })
        };
        // The pieces are lofted from the outlines named for them; a rail can be a little wider
        // than RailWidth (ATS caps reach 75 mm for 70 mm). Track that is only rails has no ballast.
        let named = |name: &str| {
            let outlines = junction
                .iter()
                .filter(|o| o.name.eq_ignore_ascii_case(name));
            outlines.cloned().collect::<Vec<_>>()
        };
        let rail = named("Rail");
        let ballast = named("Ballast");
        let [foot, _] = extent(rail.first()?, 1);
        // ASSUMPTION(Q105): the gauge is the standard one; the original reads it from the
        // section's generic properties, and uses 1.435 m when that is not between 1 mm and 10 m.
        let half = (STANDARD_GAUGE + width) / 2.0;
        let timber = Outline {
            name: "Timber".to_owned(),
            shader: "LoftTexDiff.fx".to_owned(),
            textures: vec![properties.sleeper_texture.clone()],
            stride: 0.0,
            visible: [0.0, f32::INFINITY],
            two_sided: true,
            segments: Vec::new(),
        };
        Some(Self {
            properties,
            half,
            rail,
            ballast,
            folder,
            timber,
            // Just above the ballast, which is level with the foot of the rail.
            timber_top: foot + 0.004,
        })
    }
}

/// A model on the GPU and its surfaces kept here.
type Solid = (Arc<GpuModel>, Arc<PickMesh>);

/// What to draw for a blueprint.
type Parts = Arc<Vec<Part>>;

/// The parts with each child moved as this one object has it, within the child's own frame.
// ASSUMPTION(Q88): the order of the two matrices is read from the data, not from the loader.
fn adjusted(parts: Parts, matrices: &[[f32; 16]]) -> Parts {
    if matrices.is_empty() {
        return parts;
    }
    let moved = parts.iter().map(|part| {
        let mut part = part.clone();
        if let Some((slot, mount)) = part.mount
            && let Some(matrix) = matrices.get(slot)
        {
            part.to_object =
                mount * Mat4::from_cols_array(matrix) * mount.inverse() * part.to_object;
        }
        part
    });
    Arc::new(moved.collect())
}

/// A sound of a placed object.
pub struct SceneSound {
    pub sound: PlacedSound,
    /// The object's own animation, at its start.
    pub cycle: Option<Cycle>,
}

/// The sound components of one blueprint, and the animation they may follow.
#[derive(Default)]
struct KindSounds {
    sounds: Vec<KindSound>,
    /// The first animation of the object's set, and its length.
    animation: Option<(String, f32)>,
}

#[derive(Clone)]
struct KindSound {
    /// The direct child that holds it, and that child's matrix.
    mount: Option<(usize, Mat4)>,
    /// From the sound to the object.
    to_object: Mat4,
    /// Which part of the object it is.
    part: signalling::PartId,
    proxy: String,
    place: SoundPlace,
}

/// An object standing in the world.
pub struct Object {
    parts: Parts,
    place: Placement,
    /// Which placed object it is; null where the route does not say.
    id: Guid,
}

impl Object {
    /// Its first model and where that stands.
    pub fn into_model(self) -> Option<(Arc<GpuModel>, Placement)> {
        Some((self.parts.first()?.model.clone(), self.place))
    }
}

pub struct Loader {
    library: Arc<Library>,
    uploader: Uploader,
    blueprints: Shared<BlueprintId, Parts>,
    sounds: Shared<BlueprintId, Arc<KindSounds>>,
    models: Shared<String, Option<Solid>>,
    animations: Shared<String, Option<Arc<Animation>>>,
    sections: Shared<BlueprintId, Option<Arc<Section>>>,
    textures: Shared<PathBuf, Option<GpuTexture>>,
    /// Models with text written on them, by what they are made from and the primary and
    /// secondary text.
    written: Shared<Written, Option<Arc<GpuModel>>>,
}

impl Loader {
    /// Objects that hold each other are not followed deeper than this.
    const DEPTH: usize = 8;

    pub fn library(&self) -> &Library {
        &self.library
    }

    pub fn new(library: Arc<Library>, uploader: Uploader) -> Self {
        Self {
            library,
            uploader,
            blueprints: Shared::default(),
            sounds: Shared::default(),
            models: Shared::default(),
            animations: Shared::default(),
            sections: Shared::default(),
            textures: Shared::default(),
            written: Shared::default(),
        }
    }

    /// `None` if there is nothing to draw.
    pub fn object(&self, entity: &Entity) -> Option<Object> {
        let placement = entity.placement?;
        let parts = self.parts(entity.blueprint.as_ref()?, Self::DEPTH);
        let parts = adjusted(parts, &entity.child_matrices);
        if parts.is_empty() {
            return None;
        }
        let [x, z] = placement.position.metres();
        let axis = |index: usize| Vec3::from(placement.axes[index]) * placement.scale[index];
        let place = Placement {
            position: glam::DVec3::new(x, placement.height.into(), z),
            axes: Mat3::from_cols(axis(0), axis(1), axis(2)),
        };
        Some(Object {
            parts,
            place,
            id: entity.id,
        })
    }

    /// Drops what no object uses any more.
    pub fn forget_unused(&self) {
        // In this order, because each holds on to the next.
        self.written
            .retain(|model| model.as_ref().is_none_or(|m| Arc::strong_count(m) > 1));
        self.sections
            .retain(|section| section.as_ref().is_none_or(|s| Arc::strong_count(s) > 1));
        self.blueprints.retain(|parts| Arc::strong_count(parts) > 1);
        self.models.retain(|model| {
            model
                .as_ref()
                .is_none_or(|(model, _)| Arc::strong_count(model) > 1)
        });
        self.animations
            .retain(|animation| animation.as_ref().is_none_or(|a| Arc::strong_count(a) > 1));
        self.textures
            .retain(|texture| texture.as_ref().is_none_or(|texture| !texture.is_unused()));
    }
}

/// Objects sorted by model, ready to draw.
#[derive(Default)]
pub struct Crowd {
    pub models: Vec<(Arc<GpuModel>, Vec<Placement>)>,
    /// The surfaces of each model, in the same order.
    surfaces: Vec<Arc<PickMesh>>,
    /// For each placement of each model: what moves it, if anything.
    moving: Vec<Vec<Option<Moving>>>,
    /// The models that show the time, by their index in `models`.
    clocks: Vec<(usize, Face)>,
    /// Where the hands are, the same for every copy of a clock.
    hands: HashMap<usize, NodePose>,
    /// The second of the day the clocks show.
    second: Option<u32>,
    /// The copies that scripts may dress, by the object: their model, placement and part.
    known: HashMap<Guid, Vec<(usize, usize, Slots)>>,
    /// Where the nodes of the copies that were dressed are, by model and placement.
    dressed: HashMap<(usize, usize), NodePose>,
    /// The models that scripts write text on, by their index in `models`: each is one object's own.
    texted: HashMap<usize, TextModel>,
}

/// A model of one object that scripts write text on.
struct TextModel {
    source: Arc<(String, Vec<u8>)>,
    /// What it shows now, the primary and the secondary text.
    shown: Option<(String, String)>,
}

/// A copy of a model that plays an animation all the time.
struct Moving {
    animation: Arc<Animation>,
    time: f32,
    pose: NodePose,
}

/// Drops all but the first of the objects with the same id. Null ids are all different.
pub fn without_copies(entities: impl Iterator<Item = Entity>) -> impl Iterator<Item = Entity> {
    let mut known = HashSet::new();
    entities.filter(move |entity| entity.id.is_null() || known.insert(entity.id))
}

/// Values made once, even when several threads ask at the same time.
struct Shared<K, V>(Mutex<HashMap<K, Arc<OnceLock<V>>>>);

impl<K, V> Default for Shared<K, V> {
    fn default() -> Self {
        Self(Mutex::default())
    }
}

impl<K: Eq + Hash, V: Clone> Shared<K, V> {
    fn get(&self, key: K, make: impl FnOnce() -> V) -> V {
        let slot = self.lock().entry(key).or_default().clone();
        slot.get_or_init(make).clone()
    }

    /// Keeps what is still being made.
    fn retain(&self, keep: impl Fn(&V) -> bool) {
        self.lock()
            .retain(|_, slot| Arc::strong_count(slot) > 1 || slot.get().is_none_or(&keep));
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<K, Arc<OnceLock<V>>>> {
        // Nothing is made while this is locked, so it is never left half changed.
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests;

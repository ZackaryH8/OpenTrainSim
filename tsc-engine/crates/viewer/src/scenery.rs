//! Turns placed objects into models on the GPU. Everything is loaded once and shared.

use std::collections::{HashMap, HashSet};
use std::hash::Hash;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use crate::placed_sound::Cycle;
use assets::{Animation, Library, Model, Outline};
use glam::{Mat3, Mat4, Vec3};
use render::{GpuModel, GpuTexture, NodePose, PickMesh, Placement, Uploader};
use signalling::PlacedSound;
use world::{
    BlueprintId, Clock, Entity, Guid, JunctionProperties, ObjectBlueprint, SectionBlueprint,
    SoundPlace,
};

use crate::loader::{Result, set_text};
use crate::route::named_texture_set;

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
    /// The name of the object's child it is, or is part of, in lower case; "" for its own.
    child: Arc<str>,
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
}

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
    /// Height of the underside of the rail.
    rail_foot: f32,
}

impl JunctionKit {
    /// `section` is the plain track's and `junction` the cross-section for junctions.
    fn new(
        properties: JunctionProperties,
        section: &[Outline],
        junction: Vec<Outline>,
        folder: String,
    ) -> Option<Self> {
        let width = properties.rail_width;
        let extent = |outline: &Outline, axis: usize| {
            let points = outline.segments.iter().flat_map(|s| s.points);
            points.fold([f32::MAX, f32::MIN], |[low, high], point| {
                [low.min(point[axis]), high.max(point[axis])]
            })
        };
        let (rail, rest): (Vec<_>, Vec<_>) = junction.into_iter().partition(|outline| {
            let [left, right] = extent(outline, 0);
            left >= -width && right <= width
        });
        let ballast: Vec<_> = rest
            .into_iter()
            .filter(|outline| {
                let [left, right] = extent(outline, 0);
                right - left > 2.0
            })
            .collect();
        let [foot, top] = extent(rail.first()?, 1);
        // The plain section's rail heads: flat, as wide as a rail, at its height.
        let heads: Vec<f32> = section
            .iter()
            .flat_map(|outline| &outline.segments)
            .filter_map(|segment| {
                let [[a, high], [b, other]] = segment.points;
                let flat = (high - top).abs() < 0.01 && (other - top).abs() < 0.01;
                (flat && ((a - b).abs() - width).abs() < 0.01).then_some(((a + b) / 2.0).abs())
            })
            .collect();
        let half = heads.iter().sum::<f32>() / heads.len() as f32;
        let timber = Outline {
            name: "Timber".to_owned(),
            shader: "LoftTexDiff.fx".to_owned(),
            textures: vec![properties.sleeper_texture.clone()],
            stride: 0.0,
            visible: [0.0, f32::INFINITY],
            segments: Vec::new(),
        };
        (half.is_finite() && !ballast.is_empty()).then_some(Self {
            properties,
            half,
            rail,
            ballast,
            folder,
            timber,
            // Just above the ballast, which is level with the foot of the rail.
            timber_top: foot + 0.004,
            rail_foot: foot,
        })
    }

    /// Whether a part of the plain section is left out in junctions: the rails and the ballast.
    pub fn replaces(&self, outline: &Outline) -> bool {
        let mut points = outline.segments.iter().flat_map(|segment| segment.points);
        let on_a_rail =
            |[across, _]: [f32; 2]| (across.abs() - self.half).abs() <= self.properties.rail_width;
        let low = |[_, up]: [f32; 2]| up <= self.rail_foot + 0.005;
        points.clone().all(on_a_rail) || points.all(low)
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
    child: String,
    proxy: String,
    place: SoundPlace,
}

/// Where a sound is from its object, with the route's adjustment of its children.
fn sound_offset(sound: &KindSound, matrices: &[[f32; 16]]) -> Vec3 {
    let adjusted = match sound.mount {
        Some((slot, mount)) if slot < matrices.len() => {
            let own = Mat4::from_cols_array(&matrices[slot]);
            mount * own * mount.inverse() * sound.to_object
        }
        _ => sound.to_object,
    };
    adjusted.w_axis.truncate()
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

    /// The sounds of a placed object.
    pub fn sounds(&self, entity: &Entity) -> Vec<SceneSound> {
        let (Some(placement), Some(id)) = (entity.placement, &entity.blueprint) else {
            return Vec::new();
        };
        let kind = self.kind_sounds(id, Self::DEPTH);
        if kind.sounds.is_empty() {
            return Vec::new();
        }
        let [x, z] = placement.position.metres();
        let origin = glam::DVec3::new(x, placement.height.into(), z);
        let axis = |index: usize| Vec3::from(placement.axes[index]) * placement.scale[index];
        let axes = Mat3::from_cols(axis(0), axis(1), axis(2));
        let cycle = kind.animation.as_ref().map(|(name, length)| {
            let at = Placement {
                position: origin,
                axes,
            };
            Cycle {
                controller: format!("AnimationTime_{name}"),
                length: *length,
                time: start_time(&at, *length),
            }
        });
        kind.sounds
            .iter()
            .map(|sound| {
                let offset = axes * sound_offset(sound, &entity.child_matrices);
                SceneSound {
                    sound: PlacedSound {
                        object: entity.id,
                        child: sound.child.clone(),
                        proxy: sound.proxy.clone(),
                        place: sound.place,
                        position: (origin + offset.as_dvec3()).to_array(),
                    },
                    cycle: cycle.clone(),
                }
            })
            .collect()
    }

    fn kind_sounds(&self, id: &BlueprintId, depth: usize) -> Arc<KindSounds> {
        let key = BlueprintId {
            provider: id.provider.to_lowercase(),
            product: id.product.to_lowercase(),
            path: id.path.to_lowercase(),
        };
        // What cannot be read has been reported by the drawing of it.
        self.sounds.get(key, || {
            Arc::new(self.read_sounds(id, depth).unwrap_or_default())
        })
    }

    fn read_sounds(&self, id: &BlueprintId, depth: usize) -> Option<KindSounds> {
        let bytes = self
            .library
            .read_blueprint(&id.provider, &id.product, &id.path)?
            .ok()?;
        if let Some(sound) = world::read_sound_blueprint(&bytes).ok().flatten() {
            return Some(KindSounds {
                sounds: vec![KindSound {
                    mount: None,
                    to_object: Mat4::IDENTITY,
                    child: String::new(),
                    proxy: sound.proxy,
                    place: sound.place,
                }],
                animation: None,
            });
        }
        let blueprint = ObjectBlueprint::read(&bytes).ok()?;
        let mut sounds = Vec::new();
        for (slot, child) in blueprint.children.iter().enumerate() {
            if depth == 0 || child.blueprint == *id {
                continue;
            }
            let to_parent = Mat4::from_cols_array(&child.matrix);
            let inner = self.kind_sounds(&child.blueprint, depth - 1);
            sounds.extend(inner.sounds.iter().map(|sound| KindSound {
                mount: Some((slot, to_parent)),
                to_object: to_parent * sound.to_object,
                child: child.name.to_lowercase(),
                ..sound.clone()
            }));
        }
        let animation = blueprint.named_animations.first().and_then(|(name, path)| {
            let length = self.animation(path)?.duration;
            (length > 0.0).then(|| (name.clone(), length))
        });
        Some(KindSounds { sounds, animation })
    }

    /// What a section blueprint draws along a ribbon. `None` if it draws nothing.
    pub fn section(&self, id: &BlueprintId) -> Option<Arc<Section>> {
        let key = BlueprintId {
            provider: id.provider.to_lowercase(),
            product: id.product.to_lowercase(),
            path: id.path.to_lowercase(),
        };
        self.sections.get(key, || {
            self.read_section(id)
                .inspect_err(|error| {
                    eprintln!(
                        "section {}/{}/{}: {error}",
                        id.provider, id.product, id.path
                    );
                })
                .ok()
                .flatten()
                .map(Arc::new)
        })
    }

    fn read_section(&self, id: &BlueprintId) -> Result<Option<Section>> {
        let bytes = self
            .library
            .read_blueprint(&id.provider, &id.product, &id.path)
            .ok_or("not installed")??;
        let blueprint = SectionBlueprint::read(&bytes)?;
        let Some(name) = blueprint.cross_section.filter(|_| !blueprint.editor_only) else {
            return Ok(None);
        };
        let (path, folder) = self
            .library
            .find_cross_section(&name)
            .ok_or_else(|| format!("cross-section {name} not found"))?;
        let outlines = assets::read_cross_sections(&assets::read_file(path)?)?;
        let junction =
            blueprint
                .junction
                .zip(blueprint.junction_section)
                .and_then(|(properties, name)| {
                    let (path, folder) = self.library.find_cross_section(&name)?;
                    let parts = assets::read_file(path)
                        .map_err(|error| error.to_string())
                        .and_then(|bytes| {
                            assets::read_cross_sections(&bytes).map_err(|error| error.to_string())
                        })
                        .inspect_err(|error| eprintln!("cross-section {name}: {error}"))
                        .ok()?;
                    JunctionKit::new(properties, &outlines, parts, folder.to_owned())
                });
        Ok(Some(Section {
            outlines,
            folder: folder.to_owned(),
            junction,
        }))
    }

    /// A model made by the viewer, standing at `position`. `folders` says where each texture is.
    pub fn mesh(
        &self,
        model: &Model,
        position: glam::DVec3,
        folders: &HashMap<String, String>,
    ) -> Option<Object> {
        let gpu = GpuModel::new(&self.uploader, model, |texture| {
            let folder = folders.get(&texture.to_lowercase())?;
            self.texture(folder, texture)
        });
        let part = Part {
            model: Arc::new(gpu),
            surfaces: Arc::new(PickMesh::new(model)),
            to_object: Mat4::IDENTITY,
            animation: None,
            clock: None,
            child: "".into(),
            mount: None,
        };
        Some(Object {
            id: Guid::default(),
            parts: Arc::new(vec![part]),
            place: Placement {
                position,
                axes: Mat3::IDENTITY,
            },
        })
    }

    fn parts(&self, id: &BlueprintId, depth: usize) -> Parts {
        // Letter case varies between objects of the same kind.
        let key = BlueprintId {
            provider: id.provider.to_lowercase(),
            product: id.product.to_lowercase(),
            path: id.path.to_lowercase(),
        };
        self.blueprints.get(key, || {
            let parts = self.read_parts(id, depth);
            let parts = parts.inspect_err(|error| {
                eprintln!("{}/{}/{}: {error}", id.provider, id.product, id.path);
            });
            Arc::new(parts.unwrap_or_default())
        })
    }

    fn read_parts(&self, id: &BlueprintId, depth: usize) -> Result<Vec<Part>> {
        let bytes = self
            .library
            .read_blueprint(&id.provider, &id.product, &id.path)
            .ok_or("not installed")??;
        let blueprint = ObjectBlueprint::read(&bytes)?;
        if blueprint.is_editor_only() {
            return Ok(Vec::new());
        }
        let own = blueprint
            .geometry
            .as_deref()
            .and_then(|name| self.model(name));
        let clock = match &blueprint.clock {
            Some(Clock::Analog(hands)) => Some(Face::Hands(Arc::new(
                hands.iter().map(|name| self.animation(name)).collect(),
            ))),
            Some(Clock::Digital) => blueprint
                .geometry
                .as_deref()
                .map(|name| self.digits(name, &bytes))
                .transpose()?
                .map(|digits| Face::Digits(Arc::new(digits))),
            None => None,
        };
        let animation = blueprint
            .animation
            .as_deref()
            .and_then(|name| self.animation(name));
        let mut parts: Vec<_> = own
            .map(|(model, surfaces)| Part {
                model,
                surfaces,
                to_object: Mat4::IDENTITY,
                animation,
                clock,
                child: "".into(),
                mount: None,
            })
            .into_iter()
            .collect();
        for (slot, child) in blueprint.children.iter().enumerate() {
            // A blueprint that holds itself would wait for itself for ever.
            if depth == 0 || child.blueprint == *id {
                continue;
            }
            let to_parent = Mat4::from_cols_array(&child.matrix);
            let inner = self.parts(&child.blueprint, depth - 1);
            let name: Arc<str> = child.name.to_lowercase().into();
            parts.extend(inner.iter().map(|part| Part {
                model: part.model.clone(),
                surfaces: part.surfaces.clone(),
                to_object: to_parent * part.to_object,
                animation: part.animation.clone(),
                clock: part.clock.clone(),
                child: name.clone(),
                mount: Some((slot, to_parent)),
            }));
        }
        Ok(parts)
    }

    fn model(&self, name: &str) -> Option<Solid> {
        self.models.get(name.to_lowercase(), || {
            self.read_model(name)
                .inspect_err(|error| eprintln!("model {name}: {error}"))
                .ok()
        })
    }

    fn animation(&self, name: &str) -> Option<Arc<Animation>> {
        self.animations.get(name.to_lowercase(), || {
            match self.library.read_animation(name)? {
                Ok(animation) => Some(Arc::new(animation)),
                Err(error) => {
                    eprintln!("animation {name}: {error}");
                    None
                }
            }
        })
    }

    fn read_model(&self, name: &str) -> Result<Solid> {
        let (path, folder) = self.library.find_model(name).ok_or("not found")?;
        let key = self.library.model_key(name);
        let model = assets::read_model_with_key(&assets::read_file(path)?, key.as_deref())?;
        let gpu = GpuModel::new(&self.uploader, &model, |texture| {
            self.texture(folder, texture)
        });
        Ok((Arc::new(gpu), Arc::new(PickMesh::new(&model))))
    }

    fn digits(&self, geometry: &str, blueprint: &[u8]) -> Result<Digits> {
        let (path, folder) = self.library.find_model(geometry).ok_or("not found")?;
        let key = self.library.model_key(geometry);
        let set =
            |field| named_texture_set(&self.library, blueprint, field).ok_or("no digit textures");
        Ok(Digits {
            model: assets::read_model_with_key(&assets::read_file(path)?, key.as_deref())?,
            folder: folder.to_owned(),
            primary: set("PrimaryNamedTextureSet")?,
            secondary: set("SecondaryNamedTextureSet")?,
        })
    }

    /// The clock's model showing `second` of the day (bin-blueprint.md "Clocks").
    fn show(&self, digits: &Digits, second: u32) -> GpuModel {
        let mut model = digits.model.clone();
        let text = format!("{:02}{:02}", second / 3600, second / 60 % 60);
        set_text(&mut model, &text, false, &digits.primary);
        let text = format!("{:02}", second % 60);
        set_text(&mut model, &text, true, &digits.secondary);
        GpuModel::new(&self.uploader, &model, |texture| {
            self.texture(&digits.folder, texture)
        })
    }

    fn texture(&self, folder: &str, name: &str) -> Option<GpuTexture> {
        // The game supplies the real one.
        if name.to_lowercase().ends_with("dummy") {
            return None;
        }
        // Beside the model, or else from `Assets`, as the names in a texture set are.
        let found = self
            .library
            .find_texture(folder, name)
            .or_else(|| self.library.find_texture("", name));
        let Some(path) = found else {
            eprintln!("texture {name} of {folder}: not found");
            return None;
        };
        self.textures.get(path.clone(), || {
            let read = || -> Result<_> {
                let texture = assets::read_texture(&assets::read_file(&path)?)?;
                Ok(self
                    .uploader
                    .texture(&texture)
                    .ok_or("does not fit the GPU")?)
            };
            read()
                .inspect_err(|error| eprintln!("{}: {error}", path.display()))
                .ok()
        })
    }

    /// Drops what no object uses any more.
    pub fn forget_unused(&self) {
        // In this order, because each holds on to the next.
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
    /// The copies that scripts may dress, by the object: their model, placement and child.
    known: HashMap<Guid, Vec<(usize, usize, Arc<str>)>>,
    /// Where the nodes of the copies that were dressed are, by model and placement.
    dressed: HashMap<(usize, usize), NodePose>,
}

/// A copy of a model that plays an animation all the time.
struct Moving {
    animation: Arc<Animation>,
    time: f32,
    pose: NodePose,
}

impl Crowd {
    /// `elapsed` is how long the route has been running, so that what was already moving does
    /// not start again when the objects are chosen anew.
    ///
    /// The objects named in `scripted` can be [dressed](Self::dress).
    pub fn new<'a>(
        objects: impl Iterator<Item = &'a Object>,
        elapsed: f32,
        scripted: &HashMap<Guid, usize>,
    ) -> Self {
        let mut known: HashMap<Guid, Vec<_>> = HashMap::new();
        let mut index = HashMap::new();
        let mut models: Vec<(Arc<GpuModel>, Vec<Placement>)> = Vec::new();
        let mut moving: Vec<Vec<Option<Moving>>> = Vec::new();
        let mut clocks = Vec::new();
        let mut surfaces = Vec::new();
        for Object { parts, place, id } in objects {
            for part in parts.iter() {
                let at = *index.entry(Arc::as_ptr(&part.model)).or_insert_with(|| {
                    models.push((part.model.clone(), Vec::new()));
                    moving.push(Vec::new());
                    surfaces.push(part.surfaces.clone());
                    if let Some(face) = &part.clock {
                        clocks.push((models.len() - 1, face.clone()));
                    }
                    models.len() - 1
                });
                let offset = place.axes * part.to_object.w_axis.truncate();
                let placement = Placement {
                    position: place.position + offset.as_dvec3(),
                    axes: place.axes * Mat3::from_mat4(part.to_object),
                };
                if scripted.contains_key(id) {
                    let copy = (at, models[at].1.len(), part.child.clone());
                    known.entry(*id).or_default().push(copy);
                }
                models[at].1.push(placement);
                moving[at].push(part.animation.as_ref().map(|animation| Moving {
                    animation: animation.clone(),
                    time: start_time(&placement, animation.duration) + elapsed,
                    pose: part.model.rest_pose(),
                }));
            }
        }
        let mut crowd = Self {
            models,
            surfaces,
            moving,
            clocks,
            known,
            ..Self::default()
        };
        crowd.advance(0.0);
        crowd
    }

    /// The objects here that scripts may dress.
    pub fn scripted(&self) -> impl Iterator<Item = Guid> + '_ {
        self.known.keys().copied()
    }

    /// Shows the object as its script has it: the nodes it hid or showed and moved, on the
    /// whole object (child "" for its own model, `*` for every part) or one child.
    pub fn dress(
        &mut self,
        id: Guid,
        shown: &std::collections::BTreeMap<(String, String), bool>,
        moved: &HashMap<(String, String), animation::NodePose>,
    ) {
        for (at, placement, child) in self.known.get(&id).into_iter().flatten() {
            let Some((model, _)) = self.models.get(*at) else {
                continue;
            };
            let here = |of: &str| of == "*" || of == &**child;
            let mut pose = model.rest_pose();
            // "all" sorts where its name falls, so it goes first by hand.
            for ((_, _), &visible) in shown
                .iter()
                .filter(|((of, node), _)| here(of) && node == "all")
            {
                model.show_all(&mut pose, visible);
            }
            for ((of, node), &visible) in shown {
                if here(of) && node != "all" {
                    model.show_node(&mut pose, node, visible);
                }
            }
            for ((of, node), at) in moved {
                if here(of) {
                    model.pose_node(
                        &mut pose,
                        node,
                        at.translation.map(Vec3::from),
                        at.rotation.map(glam::Quat::from_array),
                        Some(Vec3::splat(if at.mirrored { -1.0 } else { 1.0 })),
                    );
                }
            }
            model.solve(&mut pose);
            self.dressed.insert((*at, *placement), pose);
        }
    }

    /// Whether anything stands between two places.
    pub fn blocks(&self, from: glam::DVec3, to: glam::DVec3) -> bool {
        let line = (to - from).as_vec3();
        let length_squared = line.length_squared().max(1e-6);
        self.models
            .iter()
            .zip(&self.surfaces)
            .any(|((model, placements), surfaces)| {
                placements.iter().any(|place| {
                    // Objects nowhere near the line are passed over before their triangles.
                    let offset = (place.position - from).as_vec3();
                    let along = (offset.dot(line) / length_squared).clamp(0.0, 1.0);
                    let scale = [place.axes.x_axis, place.axes.y_axis, place.axes.z_axis]
                        .into_iter()
                        .fold(0.0_f32, |most, axis| most.max(axis.length()));
                    if offset.distance(line * along) > model.reach() * scale {
                        return false;
                    }
                    let into = place.axes.inverse();
                    surfaces.blocks(into * -offset, into * line, 1.0, |node| {
                        model.node_matrix(node, None)
                    })
                })
            })
    }

    /// Lets time pass for everything that plays an animation.
    pub fn advance(&mut self, seconds: f32) {
        for ((model, _), moving) in self.models.iter().zip(&mut self.moving) {
            for moving in moving.iter_mut().flatten() {
                let length = moving.animation.duration;
                if length <= 0.0 {
                    continue;
                }
                moving.time = (moving.time + seconds) % length;
                apply(model, &mut moving.pose, &moving.animation, moving.time);
                model.solve(&mut moving.pose);
            }
        }
    }

    /// Moves the clocks to `time`, seconds since midnight. They step once a second.
    pub fn set_time(&mut self, time: f64, loader: &Loader) {
        let second = time.rem_euclid(86400.0) as u32;
        if self.second.replace(second) == Some(second) {
            return;
        }
        for (at, face) in &self.clocks {
            let model = &mut self.models[*at].0;
            match face {
                Face::Digits(digits) => *model = Arc::new(loader.show(digits, second)),
                Face::Hands(hands) => {
                    let pose = self.hands.entry(*at).or_insert_with(|| model.rest_pose());
                    for (animation, turn) in hands.iter().zip(turns(second)) {
                        let Some(animation) = animation else { continue };
                        apply(model, pose, animation, turn * animation.duration);
                    }
                    model.solve(pose);
                }
            }
        }
    }

    /// Where the nodes of each placement of each model are, in the order of `models`.
    pub fn poses(&self) -> Vec<Vec<Option<&NodePose>>> {
        self.moving
            .iter()
            .enumerate()
            .map(|(at, row)| {
                let hands = self.hands.get(&at);
                row.iter()
                    .enumerate()
                    .map(|(placement, moving)| {
                        let dressed = self.dressed.get(&(at, placement));
                        dressed.or(moving.as_ref().map(|moving| &moving.pose))
                    })
                    .map(|pose| pose.or(hands))
                    .collect()
            })
            .collect()
    }
}

/// How far round the hour, minute and second hands are, 0 to 1.
fn turns(second: u32) -> [f32; 3] {
    [43200, 3600, 60].map(|round| (second % round) as f32 / round as f32)
}

/// Puts a model's nodes where an animation has them at `time`.
fn apply(model: &GpuModel, nodes: &mut NodePose, animation: &Animation, time: f32) {
    for pose in animation.sample(time) {
        model.pose_node(
            nodes,
            pose.node,
            pose.translation.map(Vec3::from),
            pose.rotation.map(glam::Quat::from_array),
            Some(Vec3::splat(if pose.mirrored { -1.0 } else { 1.0 })),
        );
    }
}

/// Where in its animation an object starts: anywhere in the first minute, as the game chooses
/// (a random number to a minute, wrapped), here from the object's place.
fn start_time(placement: &Placement, length: f32) -> f32 {
    let mut seed = placement.position.x.to_bits() ^ placement.position.z.to_bits().rotate_left(21);
    seed = seed.wrapping_mul(0x343FD).wrapping_add(0x26_9EC3);
    let fraction = ((seed >> 16) & 0x7fff) as f32 / 32768.0;
    if length > 0.0 {
        fraction * 60.0 % length
    } else {
        0.0
    }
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
mod tests {
    use super::*;

    #[test]
    fn a_sound_on_a_child_moves_as_the_route_moves_the_child() {
        let quarter = Mat4::from_rotation_y(std::f32::consts::FRAC_PI_2);
        let mount = Mat4::from_translation(Vec3::new(5.0, 0.0, 0.0)) * quarter;
        let sound = KindSound {
            mount: Some((0, mount)),
            to_object: mount * Mat4::from_translation(Vec3::new(1.0, 2.0, 0.0)),
            child: "bell".to_owned(),
            proxy: String::new(),
            place: SoundPlace::Ambient,
        };
        let near = |a: Vec3, b: Vec3| assert!(a.distance(b) < 1e-5, "{a} is not {b}");
        near(sound_offset(&sound, &[]), Vec3::new(5.0, 2.0, -1.0));
        // Three metres along the child's own X.
        let moved = Mat4::from_translation(Vec3::new(3.0, 0.0, 0.0)).to_cols_array();
        near(sound_offset(&sound, &[moved]), Vec3::new(5.0, 2.0, -4.0));
    }

    #[test]
    fn hands_turn_with_the_time_of_day() {
        // 15:30:45 is three and a half hours round a twelve hour face.
        let [hours, minutes, seconds] = turns(15 * 3600 + 30 * 60 + 45);
        assert!((hours * 12.0 - 3.5125).abs() < 1e-3);
        assert!((minutes * 60.0 - 30.75).abs() < 1e-3);
        assert!((seconds - 0.75).abs() < 1e-6);
    }

    #[test]
    fn shared_values_are_made_once_and_dropped_when_unused() {
        let shared = Shared::<u8, Arc<u8>>::default();
        let first = shared.get(1, || Arc::new(5));
        let again = shared.get(1, || unreachable!());
        assert!(Arc::ptr_eq(&first, &again));
        shared.retain(|value| Arc::strong_count(value) > 1);
        assert_eq!(shared.lock().len(), 1);
        drop((first, again));
        shared.retain(|value| Arc::strong_count(value) > 1);
        assert_eq!(shared.lock().len(), 0);
    }
}

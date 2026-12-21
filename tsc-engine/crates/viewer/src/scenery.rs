//! Turns placed objects into models on the GPU. Everything is loaded once and shared.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::hash::Hash;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use assets::{Animation, Library, Model, Outline};
use glam::{Mat3, Mat4, Vec3};
use render::{GpuModel, GpuTexture, NodePose, Placement, Uploader};
use world::{BlueprintId, Entity, ObjectBlueprint, SectionBlueprint};

use crate::loader::Result;

/// A model in an object.
pub struct Part {
    model: Arc<GpuModel>,
    to_object: Mat4,
    /// What it plays all the time.
    animation: Option<Arc<Animation>>,
}

/// The shapes swept along a ribbon.
pub struct Section {
    pub outlines: Vec<Outline>,
    /// Where its textures are looked for.
    pub folder: String,
}

/// What to draw for a blueprint.
type Parts = Arc<Vec<Part>>;

/// An object standing in the world.
pub struct Object {
    parts: Parts,
    place: Placement,
}

pub struct Loader {
    library: Arc<Library>,
    uploader: Uploader,
    blueprints: Shared<BlueprintId, Parts>,
    models: Shared<String, Option<Arc<GpuModel>>>,
    animations: Shared<String, Option<Arc<Animation>>>,
    sections: Shared<BlueprintId, Option<Arc<Section>>>,
    textures: Shared<PathBuf, Option<GpuTexture>>,
}

impl Loader {
    /// Objects that hold each other are not followed deeper than this.
    const DEPTH: usize = 8;

    pub fn new(library: Arc<Library>, uploader: Uploader) -> Self {
        Self {
            library,
            uploader,
            blueprints: Shared::default(),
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
        if parts.is_empty() {
            return None;
        }
        let [x, z] = placement.position.metres();
        let axis = |index: usize| Vec3::from(placement.axes[index]) * placement.scale[index];
        let place = Placement {
            position: glam::DVec3::new(x, placement.height.into(), z),
            axes: Mat3::from_cols(axis(0), axis(1), axis(2)),
        };
        Some(Object { parts, place })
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
        let path = self
            .library
            .find_blueprint(&id.provider, &id.product, &id.path)
            .ok_or("not installed")?;
        let blueprint = SectionBlueprint::read(&fs::read(path)?)?;
        let Some(name) = blueprint.cross_section.filter(|_| !blueprint.editor_only) else {
            return Ok(None);
        };
        let (path, folder) = self
            .library
            .find_cross_section(&name)
            .ok_or_else(|| format!("cross-section {name} not found"))?;
        Ok(Some(Section {
            outlines: assets::read_cross_sections(&fs::read(path)?)?,
            folder: folder.to_owned(),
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
            to_object: Mat4::IDENTITY,
            animation: None,
        };
        Some(Object {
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
        let path = self
            .library
            .find_blueprint(&id.provider, &id.product, &id.path)
            .ok_or("not installed")?;
        let blueprint = ObjectBlueprint::read(&fs::read(path)?)?;
        if blueprint.is_editor_only() {
            return Ok(Vec::new());
        }
        let own = blueprint
            .geometry
            .as_deref()
            .and_then(|name| self.model(name));
        let animation = blueprint
            .animation
            .as_deref()
            .and_then(|name| self.animation(name));
        let mut parts: Vec<_> = own
            .map(|model| Part {
                model,
                to_object: Mat4::IDENTITY,
                animation,
            })
            .into_iter()
            .collect();
        for child in &blueprint.children {
            // A blueprint that holds itself would wait for itself for ever.
            if depth == 0 || child.blueprint == *id {
                continue;
            }
            let to_parent = Mat4::from_cols_array(&child.matrix);
            let inner = self.parts(&child.blueprint, depth - 1);
            parts.extend(inner.iter().map(|part| Part {
                model: part.model.clone(),
                to_object: to_parent * part.to_object,
                animation: part.animation.clone(),
            }));
        }
        Ok(parts)
    }

    fn model(&self, name: &str) -> Option<Arc<GpuModel>> {
        self.models.get(name.to_lowercase(), || {
            self.read_model(name)
                .inspect_err(|error| eprintln!("model {name}: {error}"))
                .ok()
                .map(Arc::new)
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

    fn read_model(&self, name: &str) -> Result<GpuModel> {
        let (path, folder) = self.library.find_model(name).ok_or("not found")?;
        let key = self.library.model_key(name);
        let model = assets::read_model_with_key(&fs::read(path)?, key.as_deref())?;
        Ok(GpuModel::new(&self.uploader, &model, |texture| {
            self.texture(folder, texture)
        }))
    }

    fn texture(&self, folder: &str, name: &str) -> Option<GpuTexture> {
        // The game supplies the real one.
        if name.to_lowercase().ends_with("dummy") {
            return None;
        }
        let Some(path) = self.library.find_texture(folder, name) else {
            eprintln!("texture {name} of {folder}: not found");
            return None;
        };
        self.textures.get(path.clone(), || {
            let read = || -> Result<_> {
                let texture = assets::read_texture(&fs::read(&path)?)?;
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
                .is_none_or(|model| Arc::strong_count(model) > 1)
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
    /// For each placement of each model: what moves it, if anything.
    moving: Vec<Vec<Option<Moving>>>,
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
    pub fn new<'a>(objects: impl Iterator<Item = &'a Object>, elapsed: f32) -> Self {
        let mut index = HashMap::new();
        let mut models: Vec<(Arc<GpuModel>, Vec<Placement>)> = Vec::new();
        let mut moving: Vec<Vec<Option<Moving>>> = Vec::new();
        for Object { parts, place } in objects {
            for part in parts.iter() {
                let at = *index.entry(Arc::as_ptr(&part.model)).or_insert_with(|| {
                    models.push((part.model.clone(), Vec::new()));
                    moving.push(Vec::new());
                    models.len() - 1
                });
                let offset = place.axes * part.to_object.w_axis.truncate();
                let placement = Placement {
                    position: place.position + offset.as_dvec3(),
                    axes: place.axes * Mat3::from_mat4(part.to_object),
                };
                models[at].1.push(placement);
                moving[at].push(part.animation.as_ref().map(|animation| Moving {
                    animation: animation.clone(),
                    time: start_time(&placement, animation.duration) + elapsed,
                    pose: part.model.rest_pose(),
                }));
            }
        }
        let mut crowd = Self { models, moving };
        crowd.advance(0.0);
        crowd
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
                for pose in moving.animation.sample(moving.time) {
                    model.pose_node(
                        &mut moving.pose,
                        pose.node,
                        pose.translation.map(Vec3::from),
                        pose.rotation.map(glam::Quat::from_array),
                        Some(Vec3::splat(if pose.mirrored { -1.0 } else { 1.0 })),
                    );
                }
                model.solve(&mut moving.pose);
            }
        }
    }

    /// Where the nodes of each placement of each model are, in the order of `models`.
    pub fn poses(&self) -> Vec<Vec<Option<&NodePose>>> {
        self.moving
            .iter()
            .map(|row| {
                row.iter()
                    .map(|moving| moving.as_ref().map(|moving| &moving.pose))
                    .collect()
            })
            .collect()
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

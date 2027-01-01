//! What is fitted to scenery and vehicles besides their models: lights, and emitters of smoke.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use assets::Library;
use glam::{DVec3, Mat3, Mat4};
use particles::{Control, Emitter};
use render::{FlareArt, Ghost, PuffArt, Uploader};
use world::{BlueprintId, EmitterSpec, Entity, Guid, LightSpec, ObjectBlueprint};

use crate::lamps::{self, Colours, Mount, MountData};

/// What is in a blueprint and in its children.
#[derive(Default)]
struct Fittings {
    lights: Vec<Mount>,
    emitters: Vec<EmitterMount>,
    /// Something in it is animated, so the original never takes its emitters for out of view.
    moves: bool,
}

/// An emitter in a blueprint.
struct EmitterMount {
    /// As [`MountData::slots`].
    slots: Vec<usize>,
    to_object: Mat4,
    spec: Arc<EmitterSpec>,
}

/// An emitter standing in the scenery, such as a chimney.
pub struct Chimney {
    /// The object that holds it, and the way down to it there.
    pub object: Guid,
    pub slots: Vec<usize>,
    pub place: DVec3,
    pub axes: Mat3,
    /// Nothing in the object moves.
    pub stays: bool,
    pub emitter: Emitter,
    pub control: Control,
}

/// Reads the fittings out of blueprints, once each.
pub struct Kit {
    library: Arc<Library>,
    uploader: Uploader,
    fittings: Mutex<HashMap<BlueprintId, Arc<Fittings>>>,
    art: Mutex<HashMap<String, Option<Arc<FlareArt>>>>,
    anim: Mutex<HashMap<String, Option<Colours>>>,
    puffs: Mutex<HashMap<String, Option<PuffArt>>>,
}

impl Kit {
    /// Objects that hold each other are not followed deeper than this.
    const DEPTH: usize = 8;

    pub fn new(library: Arc<Library>, uploader: Uploader) -> Self {
        Self {
            library,
            uploader,
            fittings: Mutex::default(),
            art: Mutex::default(),
            anim: Mutex::default(),
            puffs: Mutex::default(),
        }
    }

    /// The lights in the object a blueprint file holds, and in its children.
    pub fn lights(&self, bytes: &[u8]) -> Vec<Mount> {
        self.read(bytes, Self::DEPTH, None).lights
    }

    fn in_id(&self, id: &BlueprintId, depth: usize) -> Arc<Fittings> {
        let key = BlueprintId {
            provider: id.provider.to_lowercase(),
            product: id.product.to_lowercase(),
            path: id.path.to_lowercase(),
        };
        let lock = || self.fittings.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(found) = lock().get(&key) {
            return found.clone();
        }
        let bytes = self
            .library
            .read_blueprint(&id.provider, &id.product, &id.path)
            .and_then(Result::ok);
        let found = Arc::new(
            bytes
                .map(|bytes| self.read(&bytes, depth, Some(id)))
                .unwrap_or_default(),
        );
        lock().insert(key, found.clone());
        found
    }

    fn read(&self, bytes: &[u8], depth: usize, own: Option<&BlueprintId>) -> Fittings {
        let Ok(blueprint) = ObjectBlueprint::read(bytes) else {
            return Fittings::default();
        };
        let mut fittings = Fittings {
            moves: blueprint.moves,
            ..Fittings::default()
        };
        if let Some(spec) = blueprint.emitter {
            // Ready for when it is drawn.
            self.puffs(&spec.texture);
            fittings.emitters.push(EmitterMount {
                slots: Vec::new(),
                to_object: Mat4::IDENTITY,
                spec: Arc::new(spec),
            });
        }
        if let Some(spec) = blueprint.light {
            let (art, ghosts) = self.flare(&spec);
            let anim = spec
                .anim_texture
                .as_deref()
                .and_then(|name| self.anim(name));
            fittings.lights.push(Arc::new(MountData {
                names: Vec::new(),
                slots: Vec::new(),
                path: Vec::new(),
                to_object: Mat4::IDENTITY,
                spec,
                art,
                ghosts,
                anim,
            }));
        }
        let mut made = 0;
        for (index, child) in blueprint.children.iter().enumerate() {
            let id = &child.blueprint;
            // A blueprint that holds itself would wait for itself for ever.
            if depth == 0
                || own == Some(id)
                || self
                    .library
                    .find_blueprint(&id.provider, &id.product, &id.path)
                    .is_none()
            {
                continue;
            }
            let slot = made;
            made += 1;
            let to_parent = Mat4::from_cols_array(&child.matrix);
            let name = child.name.to_lowercase();
            let held = self.in_id(&child.blueprint, depth - 1);
            fittings.moves |= held.moves;
            let way = |inner: &[usize]| [&[slot], inner].concat();
            fittings
                .emitters
                .extend(held.emitters.iter().map(|inner| EmitterMount {
                    slots: way(&inner.slots),
                    to_object: to_parent * inner.to_object,
                    spec: inner.spec.clone(),
                }));
            for inner in &held.lights {
                let mut names = vec![name.clone()];
                names.extend(inner.names.iter().cloned());
                let mut path = vec![index];
                path.extend(&inner.path);
                fittings.lights.push(Arc::new(MountData {
                    names,
                    slots: way(&inner.slots),
                    path,
                    to_object: to_parent * inner.to_object,
                    spec: inner.spec.clone(),
                    art: inner.art.clone(),
                    ghosts: inner.ghosts.clone(),
                    anim: inner.anim.clone(),
                }));
            }
        }
        fittings
    }

    /// The pictures of a headlight's glare, and its lens flare.
    fn flare(&self, spec: &LightSpec) -> (Option<Arc<FlareArt>>, Vec<Ghost>) {
        let Some(flare) = &spec.flare else {
            return (None, Vec::new());
        };
        let ghosts = flare
            .lens
            .iter()
            .map(|ghost| Ghost {
                picture: ghost.picture.max(0) as u32,
                scale: ghost.scale,
                offset: ghost.offset,
            })
            .collect();
        let key = format!("{}|{}", flare.texture, flare.lens_texture).to_lowercase();
        let lock = || self.art.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(found) = lock().get(&key) {
            return (found.clone(), ghosts);
        }
        let art = self.texture(&flare.texture).map(|glare| {
            let lens = self.texture(&flare.lens_texture);
            let lens = lens
                .as_ref()
                .map(|t| (t, flare.lens_pictures.max(1) as u32));
            Arc::new(self.uploader.flare_art(&glare, lens))
        });
        lock().insert(key, art.clone());
        (art, ghosts)
    }

    /// The colours in a picture that an `AnimTexture` names. Only pictures of four bytes a pixel.
    // ASSUMPTION(Q96): compressed pictures are not used for these in the original either.
    fn anim(&self, name: &str) -> Option<Colours> {
        let key = name.to_lowercase();
        let lock = || self.anim.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(found) = lock().get(&key) {
            return found.clone();
        }
        let colours = self
            .library
            .find_texture("", name)
            .and_then(|path| assets::read_file(&path).ok())
            .and_then(|bytes| assets::read_texture(&bytes).ok())
            .and_then(|texture| anim_colours(&texture))
            .map(Arc::new);
        lock().insert(key, colours.clone());
        colours
    }

    fn texture(&self, name: &str) -> Option<render::GpuTexture> {
        if name.is_empty() {
            return None;
        }
        let find = |name: &str| self.library.find_texture("", name);
        let Some(path) = assets::find_in_season(name, self.uploader.season(), find) else {
            eprintln!("texture {name}: not found");
            return None;
        };
        let read = || -> crate::loader::Result<_> {
            let texture = assets::read_texture(&assets::read_file(&path)?)?;
            Ok(self
                .uploader
                .texture(&texture)
                .ok_or("does not fit the GPU")?)
        };
        read()
            .inspect_err(|error| eprintln!("{}: {error}", path.display()))
            .ok()
    }

    /// The picture that the particles of an emitter are parts of. `None` if it cannot be had.
    pub fn puffs(&self, name: &str) -> Option<PuffArt> {
        let key = name.to_lowercase();
        let lock = || self.puffs.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(found) = lock().get(&key) {
            return found.clone();
        }
        let art = self.texture(name);
        let art = art.map(|picture| self.uploader.puff_art(&picture));
        lock().insert(key, art.clone());
        art
    }

    /// The lights and the emitters of a placed object.
    pub fn placed(&self, entity: &Entity) -> (Vec<lamps::Placed>, Vec<Chimney>) {
        let (Some(placement), Some(id)) = (entity.placement, &entity.blueprint) else {
            return Default::default();
        };
        let fittings = self.in_id(id, Self::DEPTH);
        let [x, z] = placement.position.metres();
        let origin = DVec3::new(x, placement.height.into(), z);
        // The object's scale is for its own model only.
        let axes = Mat3::from_cols_array_2d(&placement.axes);
        let lights = fittings.lights.iter().map(|mount| lamps::Placed {
            mount: mount.clone(),
            object: entity.id,
            origin,
            axes,
            // Only the object's own light is saved with it, never a child's.
            saved: entity.saved_light.filter(|_| mount.names.is_empty()),
        });
        let emitters = fittings.emitters.iter().map(|mount| {
            let aside = axes * mount.to_object.w_axis.truncate();
            Chimney {
                object: entity.id,
                slots: mount.slots.clone(),
                place: origin + DVec3::from(aside),
                axes: axes * Mat3::from_mat4(mount.to_object),
                stays: !fittings.moves,
                control: Control::of(&mount.spec),
                emitter: Emitter::new(mount.spec.clone()),
            }
        });
        (lights.collect(), emitters.collect())
    }
}

/// The pixels of a picture as colours, if it has four bytes a pixel.
fn anim_colours(texture: &assets::Texture) -> Option<Vec<[f32; 3]>> {
    use assets::PixelFormat::{Bgra8, Bgrx8};
    if !matches!(texture.format, Bgra8 | Bgrx8) {
        return None;
    }
    let image = texture.mips.first()?;
    Some(
        image
            .data
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| [p[2], p[1], p[0]].map(|byte| f32::from(byte) / 255.0))
            .collect(),
    )
}

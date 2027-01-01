//! Lamps and glare: the lights placed in the scenery and fitted to vehicles (spec: `lights.md`).

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use assets::Library;
use glam::{DVec3, Mat3, Mat4, Vec3};
use render::{Cone, Flare, FlareArt, Ghost, Lamp, Uploader};
use world::{BlueprintId, Entity, Guid, LightShape, LightSpec, ObjectBlueprint, SavedLight};

/// A light in a blueprint, with where its blueprint's tree of children puts it.
pub struct MountData {
    /// The names of the children down to this light, in lower case, outermost first. Scripts
    /// address a light by its own name, the last.
    pub names: Vec<String>,
    /// The same way down, by each child's place among those its object makes: what signal
    /// scripts' `ActivateEntity` goes by.
    pub slots: Vec<usize>,
    /// Which entry of each blueprint's children leads to it, as in [`script::Child`].
    pub path: Vec<usize>,
    /// From the light to the object that holds it.
    pub to_object: Mat4,
    pub spec: LightSpec,
    art: Option<Arc<FlareArt>>,
    ghosts: Vec<Ghost>,
    /// The colours of an `AnimTexture`, one per pixel.
    anim: Option<Colours>,
}

pub type Mount = Arc<MountData>;

/// The colours of the pixels of a picture.
type Colours = Arc<Vec<[f32; 3]>>;

/// What scripts did to a light, and how strongly it is on.
#[derive(Debug, Clone, Copy, Default)]
pub struct Lit {
    /// 0 for off to 1 for fully on.
    pub strength: f32,
    pub colour: Option<[f32; 3]>,
    /// The colour the route saved for it. The glare takes this or the blueprint's, and never a
    /// script's: the original reads it once, when the light is made.
    pub saved_colour: Option<[f32; 3]>,
    pub range: Option<f32>,
    /// The half-angle of the cone beyond which there is no light, and that within which
    /// there is full light.
    pub outer: Option<f32>,
    pub inner: Option<f32>,
    /// The game's clock, in seconds, for lights whose colour flickers.
    pub seconds: f64,
}

/// Reads the lights out of blueprints, once each.
pub struct Kit {
    library: Arc<Library>,
    uploader: Uploader,
    mounts: Mutex<HashMap<BlueprintId, Arc<Vec<Mount>>>>,
    art: Mutex<HashMap<String, Option<Arc<FlareArt>>>>,
    anim: Mutex<HashMap<String, Option<Colours>>>,
}

impl Kit {
    /// Objects that hold each other are not followed deeper than this.
    const DEPTH: usize = 8;

    pub fn new(library: Arc<Library>, uploader: Uploader) -> Self {
        Self {
            library,
            uploader,
            mounts: Mutex::default(),
            art: Mutex::default(),
            anim: Mutex::default(),
        }
    }

    /// The lights in the object a blueprint file holds, and in its children.
    pub fn in_blueprint(&self, bytes: &[u8]) -> Vec<Mount> {
        self.read(bytes, Self::DEPTH, None)
    }

    fn in_id(&self, id: &BlueprintId, depth: usize) -> Arc<Vec<Mount>> {
        let key = BlueprintId {
            provider: id.provider.to_lowercase(),
            product: id.product.to_lowercase(),
            path: id.path.to_lowercase(),
        };
        let lock = || self.mounts.lock().unwrap_or_else(PoisonError::into_inner);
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

    fn read(&self, bytes: &[u8], depth: usize, own: Option<&BlueprintId>) -> Vec<Mount> {
        let Ok(blueprint) = ObjectBlueprint::read(bytes) else {
            return Vec::new();
        };
        let mut mounts = Vec::new();
        if let Some(spec) = blueprint.light {
            let (art, ghosts) = self.flare(&spec);
            let anim = spec
                .anim_texture
                .as_deref()
                .and_then(|name| self.anim(name));
            mounts.push(Arc::new(MountData {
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
            for inner in self.in_id(&child.blueprint, depth - 1).iter() {
                let mut names = vec![name.clone()];
                names.extend(inner.names.iter().cloned());
                let mut slots = vec![slot];
                slots.extend(&inner.slots);
                let mut path = vec![index];
                path.extend(&inner.path);
                mounts.push(Arc::new(MountData {
                    names,
                    slots,
                    path,
                    to_object: to_parent * inner.to_object,
                    spec: inner.spec.clone(),
                    art: inner.art.clone(),
                    ghosts: inner.ghosts.clone(),
                    anim: inner.anim.clone(),
                }));
            }
        }
        mounts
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
            eprintln!("flare texture {name}: not found");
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

    /// The lights of a placed object.
    pub fn placed(&self, entity: &Entity) -> Vec<Placed> {
        let (Some(placement), Some(id)) = (entity.placement, &entity.blueprint) else {
            return Vec::new();
        };
        let mounts = self.in_id(id, Self::DEPTH);
        if mounts.is_empty() {
            return Vec::new();
        }
        let [x, z] = placement.position.metres();
        let origin = DVec3::new(x, placement.height.into(), z);
        // The object's scale is for its own model only.
        let axes = Mat3::from_cols_array_2d(&placement.axes);
        mounts
            .iter()
            .map(|mount| Placed {
                mount: mount.clone(),
                object: entity.id,
                origin,
                axes,
                // Only the object's own light is saved with it, never a child's.
                saved: entity.saved_light.filter(|_| mount.names.is_empty()),
            })
            .collect()
    }
}

/// A light standing in the scenery.
pub struct Placed {
    pub mount: Mount,
    /// The object that holds it.
    pub object: Guid,
    /// Where the object that holds it stands, and how it is turned.
    pub origin: DVec3,
    pub axes: Mat3,
    /// What the route saved for this light, in place of its blueprint's.
    pub saved: Option<SavedLight>,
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

impl Placed {
    /// Adds what it lights, if it is on and could reach anything near `eye`. `darkness` is 0
    /// by day and 1 at night. `script` is what its object's script has done to it.
    pub fn add<'a>(
        &'a self,
        eye: DVec3,
        darkness: f32,
        script: &script::Light,
        seconds: f64,
        lamps: &mut Vec<Lamp>,
        flares: &mut Vec<Flare<'a>>,
    ) {
        let strength = match script.active {
            Some(lit) => f32::from(u8::from(lit)),
            None if self.mount.spec.day_night => darkness,
            None => 1.0,
        };
        let saved = self.saved.unwrap_or_default();
        let lit = Lit {
            strength,
            seconds,
            colour: script.colour.or(saved.colour),
            saved_colour: saved.colour,
            range: script.range.or(saved.radius),
            outer: script.umbra.or(saved.phi),
            inner: script.penumbra.or(saved.theta),
        };
        add(&self.mount, self.origin, self.axes, eye, lit, lamps, flares);
    }
}

/// How far from a lamp a surface it lights may be seen.
const SEEN: f64 = 600.0;

/// Adds a light that stands in the frame of an object at `origin` with `axes`.
pub fn add<'a>(
    mount: &'a MountData,
    origin: DVec3,
    axes: Mat3,
    eye: DVec3,
    lit: Lit,
    lamps: &mut Vec<Lamp>,
    flares: &mut Vec<Flare<'a>>,
) {
    if lit.strength <= 0.0 {
        return;
    }
    let spec = &mount.spec;
    let position = origin + DVec3::from(axes * mount.to_object.w_axis.truncate());
    let range = lit.range.unwrap_or(spec.radius);
    if position.distance(eye) > f64::from(range) + SEEN {
        return;
    }
    // A table of colours replaces the colour of the light: a pixel in turn, 32 a second.
    let table = mount
        .anim
        .as_deref()
        .and_then(|table| (!table.is_empty()).then_some(table))
        .map(|table| table[(lit.seconds * 32.0).max(0.0) as usize % table.len()]);
    let colour = table
        .or(lit.colour)
        .unwrap_or(spec.colour)
        .map(|part| part * lit.strength);
    let axis = (axes * mount.to_object.transform_vector3(Vec3::Z)).normalize_or_zero();
    let cone = match spec.shape {
        LightShape::Point => None,
        LightShape::Spot { outer, inner } => Some(Cone {
            axis,
            outer: lit.outer.unwrap_or(outer),
            inner: lit.inner.unwrap_or(inner),
        }),
    };
    lamps.push(Lamp {
        position,
        colour,
        range,
        cone,
    });
    let (Some(flare), Some(art), Some(cone)) = (&spec.flare, &mount.art, &cone) else {
        return;
    };
    flares.push(Flare {
        position,
        axis,
        cone: cone.outer,
        colour: lit.saved_colour.unwrap_or(spec.colour),
        art,
        size: flare.size,
        start_size: flare.start_size,
        fade: [flare.fade_start, flare.fade_end],
        extrusion: flare.extrusion,
        lens_intensity: flare.lens_intensity,
        ghosts: &mount.ghosts,
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mount(shape: LightShape, to_object: Mat4) -> MountData {
        MountData {
            names: vec!["headlight".into()],
            slots: vec![0],
            path: vec![0],
            to_object,
            spec: LightSpec {
                shape,
                radius: 40.0,
                colour: [1.0, 0.5, 0.25],
                day_night: false,
                projected_texture: None,
                anim_texture: None,
                flare: None,
            },
            art: None,
            ghosts: Vec::new(),
            anim: None,
        }
    }

    fn lit(strength: f32) -> Lit {
        Lit {
            strength,
            ..Lit::default()
        }
    }

    #[test]
    fn a_light_that_is_off_adds_nothing() {
        let (mut lamps, mut flares) = (Vec::new(), Vec::new());
        let spot = mount(LightShape::Point, Mat4::IDENTITY);
        let eye = DVec3::ZERO;
        add(
            &spot,
            eye,
            Mat3::IDENTITY,
            eye,
            lit(0.0),
            &mut lamps,
            &mut flares,
        );
        assert!(lamps.is_empty());
    }

    #[test]
    fn a_spot_light_shines_along_its_own_forward_axis_turned_with_its_object() {
        let spot = mount(
            LightShape::Spot {
                outer: 30.0,
                inner: 10.0,
            },
            Mat4::from_translation(Vec3::new(1.0, 2.0, 10.0)),
        );
        // The object faces east: its +Z is the world's +X.
        let axes = Mat3::from_rotation_y(90.0_f32.to_radians());
        let (mut lamps, mut flares) = (Vec::new(), Vec::new());
        let origin = DVec3::new(100.0, 0.0, 0.0);
        add(
            &spot,
            origin,
            axes,
            origin,
            lit(0.5),
            &mut lamps,
            &mut flares,
        );
        let lamp = lamps[0];
        let cone = lamp.cone.unwrap();
        assert!((cone.axis - Vec3::X).length() < 1e-5, "{:?}", cone.axis);
        // 10 metres ahead and 1 to the side, which is 1 metre south of an eastbound object.
        assert!((lamp.position - DVec3::new(110.0, 2.0, -1.0)).length() < 1e-4);
        assert_eq!(lamp.colour, [0.5, 0.25, 0.125]);
        assert_eq!(lamp.range, 40.0);
    }

    #[test]
    fn scripts_change_colour_range_and_angles() {
        let spot = mount(
            LightShape::Spot {
                outer: 30.0,
                inner: 10.0,
            },
            Mat4::IDENTITY,
        );
        let changed = Lit {
            strength: 1.0,
            colour: Some([0.0, 1.0, 0.0]),
            saved_colour: None,
            range: Some(5.0),
            outer: Some(60.0),
            inner: None,
            seconds: 0.0,
        };
        let (mut lamps, mut flares) = (Vec::new(), Vec::new());
        let eye = DVec3::ZERO;
        add(
            &spot,
            eye,
            Mat3::IDENTITY,
            eye,
            changed,
            &mut lamps,
            &mut flares,
        );
        assert_eq!(lamps[0].colour, [0.0, 1.0, 0.0]);
        assert_eq!(lamps[0].range, 5.0);
        let cone = lamps[0].cone.unwrap();
        assert_eq!((cone.outer, cone.inner), (60.0, 10.0));
    }

    #[test]
    fn lights_too_far_away_are_left_out() {
        let point = mount(LightShape::Point, Mat4::IDENTITY);
        let (mut lamps, mut flares) = (Vec::new(), Vec::new());
        let far = DVec3::new(5000.0, 0.0, 0.0);
        add(
            &point,
            DVec3::ZERO,
            Mat3::IDENTITY,
            far,
            lit(1.0),
            &mut lamps,
            &mut flares,
        );
        assert!(lamps.is_empty());
    }

    #[test]
    fn a_table_of_colours_replaces_the_colour_in_turn_32_a_second() {
        let mut flicker = mount(LightShape::Point, Mat4::IDENTITY);
        flicker.anim = Some(Arc::new(vec![[0.1, 0.0, 0.0], [0.0, 0.2, 0.0]]));
        let at = |seconds: f64| {
            let (mut lamps, mut flares) = (Vec::new(), Vec::new());
            let lit = Lit {
                strength: 1.0,
                seconds,
                ..Lit::default()
            };
            let none = DVec3::ZERO;
            add(
                &flicker,
                none,
                Mat3::IDENTITY,
                none,
                lit,
                &mut lamps,
                &mut flares,
            );
            lamps[0].colour
        };
        assert_eq!(at(0.0), [0.1, 0.0, 0.0]);
        assert_eq!(at(1.0 / 32.0), [0.0, 0.2, 0.0]);
        assert_eq!(at(2.0 / 32.0), [0.1, 0.0, 0.0]);
    }
}

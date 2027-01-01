//! Lamps and glare: the lights placed in the scenery and fitted to vehicles (spec: `lights.md`).

use std::sync::Arc;

use glam::{DVec3, Mat3, Mat4, Vec3};
use render::{Cone, Flare, FlareArt, Ghost, Lamp};
use world::{Guid, LightShape, LightSpec, SavedLight};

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
    pub art: Option<Arc<FlareArt>>,
    pub ghosts: Vec<Ghost>,
    /// The colours of an `AnimTexture`, one per pixel.
    pub anim: Option<Colours>,
}

pub type Mount = Arc<MountData>;

/// The colours of the pixels of a picture.
pub type Colours = Arc<Vec<[f32; 3]>>;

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

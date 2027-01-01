//! Local lights: lamps that light what is near them, and the glare drawn at headlights.

use bytemuck::{Pod, Zeroable};
use glam::{DVec3, Vec3, Vec4};

use crate::camera::View;
use crate::renderer::Uploader;
use crate::texture::GpuTexture;

/// The most lamps that light a frame; the nearest in view are chosen. The original has no limit:
/// it draws every light whose volume is in view, which a forward renderer cannot.
// ASSUMPTION(Q94): a limit of this many lamps is not seen on the routes.
pub(crate) const MAX_LAMPS: usize = 256;

/// Lamps are ranked as if no more reached than this far, so that a few wide fill lights do not
/// crowd out the small ones that are nearer.
const NEAR_RANGE: f32 = 40.0;

/// How far past a lamp's range the surfaces it lights can be seen from.
const SEEN_BEYOND: f32 = 500.0;

/// A light that shines from one place.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lamp {
    pub position: DVec3,
    /// Red, green and blue, already scaled by how strongly it is on.
    pub colour: [f32; 3],
    /// Beyond this many metres it adds nothing.
    pub range: f32,
    /// `None` for light all round.
    pub cone: Option<Cone>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cone {
    /// Unit vector along which it shines.
    pub axis: Vec3,
    /// Half-angles of the cone, in degrees: full strength inside `inner`, none beyond `outer`.
    pub outer: f32,
    pub inner: f32,
}

/// How a lamp is laid out in the frame uniform (see `Lamp` in `frame.wgsl`).
#[derive(Clone, Copy, Pod, Zeroable, Default)]
#[repr(C)]
pub(crate) struct GpuLamp {
    pub(crate) position_range: [f32; 4],
    pub(crate) colour_inner: [f32; 4],
    pub(crate) direction_outer: [f32; 4],
}

impl GpuLamp {
    /// Whether it lights any of a sphere, whose `centre` is relative to the camera.
    pub fn reaches(&self, centre: Vec3, radius: f32) -> bool {
        let [x, y, z, range] = self.position_range;
        centre.distance_squared(Vec3::new(x, y, z)) < (range + radius).powi(2)
    }
}

/// The cosines of a cone's angles, which are half-angles in degrees (the blueprint's `Phi` and
/// `Theta`, the script's umbra and penumbra), the outer one a little below the inner.
fn cosines(cone: &Cone) -> (f32, f32) {
    let half = |degrees: f32| degrees.clamp(0.0, 89.0).to_radians().cos();
    let outer = half(cone.outer);
    (outer, half(cone.inner).max(outer + 1e-3))
}

/// The nearest lamps whose reach is in view, for the frame.
pub(crate) fn choose(view: &View, lamps: &[Lamp]) -> (u32, [GpuLamp; MAX_LAMPS]) {
    let mut near: Vec<(f32, Vec3, &Lamp)> =
        lamps
            .iter()
            .filter(|lamp| lamp.range > 0.0 && lamp.colour.iter().any(|&part| part > 0.0))
            .filter_map(|lamp| {
                let relative = (lamp.position - view.eye).as_vec3();
                let distance = relative.length();
                (distance < lamp.range + SEEN_BEYOND && view.sees(relative, lamp.range))
                    .then_some((distance - lamp.range.min(NEAR_RANGE), relative, lamp))
            })
            .collect();
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut chosen = [GpuLamp::default(); MAX_LAMPS];
    let count = near.len().min(MAX_LAMPS);
    for (slot, (_, relative, lamp)) in chosen.iter_mut().zip(&near) {
        let [r, g, b] = lamp.colour;
        let (axis, outer, inner) = match &lamp.cone {
            Some(cone) => {
                let (outer, inner) = cosines(cone);
                (cone.axis, outer, inner)
            }
            None => (Vec3::Z, -2.0, 1.0),
        };
        *slot = GpuLamp {
            position_range: relative.extend(lamp.range).to_array(),
            colour_inner: [r, g, b, inner],
            direction_outer: axis.extend(outer).to_array(),
        };
    }
    (count as u32, chosen)
}

/// The pictures of a headlight's glare, shared by all of that kind.
#[derive(Clone)]
pub struct FlareArt {
    pub(crate) glare: wgpu::BindGroup,
    pub(crate) lens: Option<(wgpu::BindGroup, u32)>,
}

impl Uploader {
    /// `lens` is a texture of `pictures` ghosts side by side.
    pub fn flare_art(&self, glare: &GpuTexture, lens: Option<(&GpuTexture, u32)>) -> FlareArt {
        // The material's own values are not used.
        let unused = [0_u8; size_of::<crate::model::MaterialUniform>()];
        FlareArt {
            glare: self.material_bind_group(&unused, self.with_white(glare)),
            lens: lens.map(|(texture, pictures)| {
                (
                    self.material_bind_group(&unused, self.with_white(texture)),
                    pictures.max(1),
                )
            }),
        }
    }
}

impl Uploader {
    pub(crate) fn with_white<'a>(&'a self, first: &'a GpuTexture) -> [&'a GpuTexture; 4] {
        [first, &self.white, &self.white, &self.white]
    }
}

/// One picture of a lens flare.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ghost {
    pub picture: u32,
    /// Fractions of the height of the picture.
    pub scale: [f32; 2],
    /// The light's place on the screen, from the middle, times this: 1 is at the light.
    pub offset: f32,
}

/// The glare quad that the original draws to ask whether the lamp is seen, as a part of the
/// glare's size. It is drawn like the glare, so lamps with a lens flare have a brighter middle.
const PROBE: f32 = 0.25;

/// The glare at a lamp, which shows to those who look into it.
pub struct Flare<'a, Art = FlareArt> {
    pub position: DVec3,
    /// Unit vector along which the lamp shines.
    pub axis: Vec3,
    /// Outer half-angle of the lamp's cone, in degrees.
    pub cone: f32,
    pub colour: [f32; 3],
    pub art: &'a Art,
    /// Width and height in metres at `fade[1]` and beyond, and at `fade[0]`.
    pub size: [f32; 2],
    pub start_size: [f32; 2],
    pub fade: [f32; 2],
    /// Metres towards the viewer.
    pub extrusion: f32,
    pub lens_intensity: f32,
    pub ghosts: &'a [Ghost],
}

/// One quad as the shader takes it.
#[derive(Clone, Copy, Pod, Zeroable)]
#[repr(C)]
pub(crate) struct Quad {
    centre: [f32; 3],
    half: [f32; 2],
    picture: [f32; 2],
    colour: [f32; 4],
    probe: [f32; 3],
    probe_half: [f32; 2],
}

pub(crate) const QUAD_ATTRIBUTES: [wgpu::VertexAttribute; 6] = wgpu::vertex_attr_array![
    0 => Float32x3, 1 => Float32x2, 2 => Float32x2, 3 => Float32x4, 4 => Float32x3, 5 => Float32x2
];

/// What to draw for glares: the quads, and which pictures and quads go together.
pub(crate) struct FlarePlan<'a> {
    pub quads: Vec<Quad>,
    /// The picture's bind group and which quads, for the glares in the scene.
    pub glares: Vec<(&'a wgpu::BindGroup, std::ops::Range<u32>)>,
    /// The same for the ghosts of lens flares, which go over everything.
    pub ghosts: Vec<(&'a wgpu::BindGroup, std::ops::Range<u32>)>,
}

pub(crate) fn plan_flares<'a>(view: &View, aspect: f32, flares: &[Flare<'a>]) -> FlarePlan<'a> {
    let mut plan = FlarePlan {
        quads: Vec::new(),
        glares: Vec::new(),
        ghosts: Vec::new(),
    };
    for flare in flares {
        let lens = flare.art.lens.as_ref();
        let (glares, ghosts) = flare_quads(view, aspect, flare, lens.map(|(_, count)| *count));
        let mut add = |quads: Vec<Quad>| {
            let first = plan.quads.len() as u32;
            plan.quads.extend(quads);
            first..plan.quads.len() as u32
        };
        let (glares, ghosts) = (add(glares), add(ghosts));
        if !glares.is_empty() {
            plan.glares.push((&flare.art.glare, glares));
        }
        if let Some((lens, _)) = lens.filter(|_| !ghosts.is_empty()) {
            plan.ghosts.push((lens, ghosts));
        }
    }
    plan
}

/// The quads of one lamp's glare, and those of its ghosts if its lens texture holds `pictures`.
fn flare_quads<Art>(
    view: &View,
    aspect: f32,
    flare: &Flare<Art>,
    pictures: Option<u32>,
) -> (Vec<Quad>, Vec<Quad>) {
    let (mut glares, mut ghosts) = (Vec::new(), Vec::new());
    let relative = (flare.position - view.eye).as_vec3();
    let distance = relative.length();
    let [near, far] = flare.fade;
    // Nothing is seen of a glare from beyond its end distance.
    if distance < 0.2 || distance > far {
        return (glares, ghosts);
    }
    // Strength is the cosine of the angle off the lamp's axis, as seen from the front only.
    let to_eye = -relative / distance;
    let facing = flare.axis.dot(to_eye).max(0.0);
    if facing <= 0.0 {
        return (glares, ghosts);
    }
    // 0 up to the start distance and 1 at the end, where it has faded out.
    let grown = if far > near {
        ((distance - near) / (far - near)).clamp(0.0, 1.0)
    } else {
        1.0
    };
    // The glare grows from its start size to its size between the two distances.
    let half = |index: usize| {
        let size = flare.start_size[index] + (flare.size[index] - flare.start_size[index]) * grown;
        size / 2.0
    };
    let centre = (relative + to_eye * flare.extrusion.min(distance * 0.5)).to_array();
    let [r, g, b] = flare.colour;
    let glare = |part: f32| Quad {
        centre,
        half: [half(0) * part, half(1) * part],
        picture: [0.0, 1.0],
        colour: [r, g, b, facing],
        probe: [0.0; 3],
        probe_half: [0.0; 2],
    };
    if half(0) > 0.0 {
        glares.push(glare(1.0));
        if !flare.ghosts.is_empty() {
            glares.push(glare(PROBE));
        }
    }

    let Some(pictures) = pictures else {
        return (glares, ghosts);
    };
    let clip = view.matrix * Vec4::from((relative, 1.0));
    if clip.w <= 0.0 || flare.ghosts.is_empty() {
        return (glares, ghosts);
    }
    let at = [clip.x / clip.w, clip.y / clip.w];
    // The ghosts take no colour from the lamp.
    let strength = flare.lens_intensity * facing * (1.0 - grown);
    if strength <= 0.0 {
        return (glares, ghosts);
    }
    for ghost in flare.ghosts {
        ghosts.push(Quad {
            centre: [at[0] * ghost.offset, at[1] * ghost.offset, 0.0],
            half: [ghost.scale[0] / aspect, ghost.scale[1]],
            picture: [(ghost.picture % pictures) as f32, pictures as f32],
            colour: [1.0, 1.0, 1.0, strength],
            probe: centre,
            probe_half: [half(0) * PROBE, half(1) * PROBE],
        });
    }
    (glares, ghosts)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lamp(at: [f64; 3], range: f32) -> Lamp {
        Lamp {
            position: DVec3::from(at),
            colour: [1.0; 3],
            range,
            cone: None,
        }
    }

    fn ahead() -> View {
        View::new(
            &crate::camera::Camera {
                position: DVec3::ZERO,
                yaw: 0.0,
                pitch: 0.0,
                roll: 0.0,
                fov: 1.0,
            },
            1.0,
        )
    }

    #[test]
    fn a_lens_flare_adds_a_bright_middle_and_its_ghosts_take_no_colour() {
        let ghosts = [Ghost {
            picture: 1,
            scale: [0.1, 0.1],
            offset: -1.0,
        }];
        let flare = Flare {
            position: DVec3::new(0.0, 0.0, 10.0),
            axis: -Vec3::Z,
            cone: 30.0,
            colour: [1.0, 0.0, 0.0],
            art: &(),
            size: [4.0, 4.0],
            start_size: [0.0, 0.0],
            fade: [0.0, 40.0],
            extrusion: 1.0,
            lens_intensity: 0.8,
            ghosts: &ghosts,
        };
        let (glares, ghosts) = flare_quads(&ahead(), 1.0, &flare, Some(4));
        let halves: Vec<f32> = glares.iter().map(|quad| quad.half[0]).collect();
        assert_eq!(halves, [0.5, 0.125]);
        assert_eq!(glares[0].colour, [1.0, 0.0, 0.0, 1.0]);
        assert_eq!(ghosts[0].colour[..3], [1.0; 3]);
        assert!((ghosts[0].colour[3] - 0.6).abs() < 1e-6);
        assert_eq!(ghosts[0].probe_half, [0.125; 2]);
    }

    #[test]
    fn a_lamp_reaches_what_its_range_touches() {
        let lamp = GpuLamp {
            position_range: [10.0, 0.0, 0.0, 4.0],
            ..Default::default()
        };
        assert!(lamp.reaches(Vec3::new(10.0, 1.0, 0.0), 0.0));
        assert!(lamp.reaches(Vec3::new(4.5, 0.0, 0.0), 2.0));
        assert!(!lamp.reaches(Vec3::new(3.5, 0.0, 0.0), 2.0));
    }

    #[test]
    fn the_nearest_lamps_are_chosen() {
        let lamps: Vec<_> = (0..300)
            .map(|index| lamp([0.0, 0.0, f64::from(index) + 1.0], 0.5))
            .collect();
        let (count, chosen) = choose(&ahead(), &lamps);
        assert_eq!(count as usize, MAX_LAMPS);
        assert_eq!(chosen[0].position_range[2], 1.0);
        assert_eq!(chosen[MAX_LAMPS - 1].position_range[2], MAX_LAMPS as f32);
    }

    #[test]
    fn lamps_too_far_or_out_of_view_are_left_out() {
        let lamps = [
            lamp([0.0, 0.0, 2000.0], 50.0),
            lamp([0.0, 0.0, 100.0], 50.0),
            lamp([0.0, 0.0, -300.0], 50.0),
        ];
        let (count, chosen) = choose(&ahead(), &lamps);
        assert_eq!(count, 1);
        assert_eq!(chosen[0].position_range[2], 100.0);
    }

    #[test]
    fn a_point_light_has_no_cone_and_a_spot_light_has() {
        let mut spot = lamp([0.0, 0.0, 10.0], 20.0);
        spot.cone = Some(Cone {
            axis: Vec3::Z,
            outer: 60.0,
            inner: 20.0,
        });
        let (_, chosen) = choose(&ahead(), &[lamp([1.0, 0.0, 5.0], 20.0), spot]);
        let outer: Vec<f32> = chosen[..2].iter().map(|l| l.direction_outer[3]).collect();
        assert!(outer.contains(&-2.0));
        assert!(
            outer
                .iter()
                .any(|c| (c - 60.0_f32.to_radians().cos()).abs() < 1e-6)
        );
    }

    #[test]
    fn the_inner_cone_is_always_inside_the_outer() {
        let (outer, inner) = cosines(&Cone {
            axis: Vec3::Z,
            outer: 10.0,
            inner: 30.0,
        });
        assert!(inner > outer);
    }
}

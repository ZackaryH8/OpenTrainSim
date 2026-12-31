//! Flat stretches of water: a rectangle with waves that mirrors the sky (spec:
//! `tsc-spec/specs/water.md`).
//!
//! It is drawn after all that is solid, whose depths it reads to know how deep it is. The sky in
//! it is drawn first, as seen from below the surface. As the sky is equally far from everywhere,
//! one picture does for water at any height.
// ASSUMPTION(Q147): this is the original's level 2, whatever the setting, and has no fog.

use bytemuck::{Pod, Zeroable};
use glam::{DVec3, Vec3};

pub(crate) use draw::Waters;

use crate::camera::{Camera, View};

mod draw;

/// A stretch of water.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Water {
    pub centre: DVec3,
    /// From the middle to the middle of its edges, along its own X and Z.
    pub sides: [Vec3; 2],
    /// What is seen where it is deep.
    pub colour: [f32; 3],
    /// How deep that is, in metres. With 0 it is everywhere.
    pub murk_depth: f32,
    /// Whether it mirrors the sky. If not, it mirrors the fixed picture shiny surfaces do.
    pub reflects: bool,
}

/// `Surface` in `water.wgsl`.
#[derive(Debug, Clone, Copy, Pod, Zeroable, PartialEq)]
#[repr(C)]
struct Surface {
    centre: Vec3,
    sides: [Vec3; 2],
    colour: [f32; 3],
    murk_depth: f32,
}

/// `Waves` in `water.wgsl`.
#[derive(Debug, Clone, Copy, Pod, Zeroable, PartialEq)]
#[repr(C)]
struct Waves {
    eye: [f32; 2],
    moved: [f32; 2],
}

impl Waves {
    /// `time` is in seconds.
    fn new(eye: DVec3, time: f64) -> Self {
        // Metres in which all the sizes of the waves, 7, 9 and 13, fit whole.
        const ROUND: f64 = 819.0;
        Self {
            eye: [eye.x, eye.z].map(|metres| metres.rem_euclid(ROUND) as f32),
            moved: [0.2, 0.021].map(|speed| (time * speed).rem_euclid(1.0) as f32),
        }
    }
}

/// The surfaces in view, those that mirror the sky first, and how many of them do. What is higher
/// comes later in each part, so that it covers what it lies on.
fn in_view(view: &View, waters: &[Water]) -> (Vec<Surface>, u32) {
    let mut seen: Vec<_> = waters
        .iter()
        .filter(|water| {
            let [x, z] = water.sides.map(Vec3::length);
            view.sees((water.centre - view.eye).as_vec3(), x.hypot(z))
        })
        .collect();
    seen.sort_by(|a, b| {
        let mirrors = b.reflects.cmp(&a.reflects);
        mirrors.then(a.centre.y.total_cmp(&b.centre.y))
    });
    let mirrors = seen.iter().filter(|water| water.reflects).count();
    let surfaces = seen.iter().map(|water| Surface {
        centre: (water.centre - view.eye).as_vec3(),
        sides: water.sides,
        colour: water.colour,
        murk_depth: water.murk_depth,
    });
    (surfaces.collect(), mirrors as u32)
}

/// The camera's image in a level mirror, its picture turned the right way up: what `camera` sees
/// at some height of the picture, this one sees at the same height from the other edge.
pub(crate) fn mirrored(camera: &Camera) -> Camera {
    Camera {
        pitch: -camera.pitch,
        roll: -camera.roll,
        ..*camera
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn camera() -> Camera {
        Camera {
            position: DVec3::new(5000.0, 50.0, -3000.0),
            yaw: 0.7,
            pitch: -0.3,
            roll: 0.2,
            fov: 1.0,
        }
    }

    #[test]
    fn the_mirror_sees_what_the_water_reflects() {
        let camera = camera();
        for (u, v) in [(0.5, 0.5), (0.1, 0.2), (0.8, 0.9)] {
            let ray = camera.ray(u, v, 1.6);
            let from_below = mirrored(&camera).ray(u, 1.0 - v, 1.6);
            let reflected = ray * Vec3::new(1.0, -1.0, 1.0);
            assert!(from_below.distance(reflected) < 1e-5, "{from_below}");
        }
    }

    #[test]
    fn waves_go_on_where_the_count_starts_again() {
        let place = |x, size: f64| {
            let eye = Waves::new(DVec3::new(x, 0.0, 0.0), 0.0).eye[0];
            (f64::from(eye) / size).fract()
        };
        for size in [7.0, 9.0, 13.0] {
            assert!((place(1_000_000.5, size) - (1_000_000.5 / size).fract()).abs() < 1e-4);
        }
        let moved = Waves::new(DVec3::ZERO, 7.5).moved;
        assert!((moved[0] - 0.5).abs() < 1e-6 && (moved[1] - 0.1575).abs() < 1e-6);
    }

    #[test]
    fn only_water_in_view_is_drawn_and_the_higher_covers_the_lower() {
        let camera = Camera {
            position: DVec3::new(0.0, 10.0, 0.0),
            yaw: 0.0,
            pitch: 0.0,
            ..camera()
        };
        let water = |height, z, reflects| Water {
            centre: DVec3::new(0.0, height, z),
            sides: [Vec3::X * 20.0, Vec3::Z * 10.0],
            colour: [0.0; 3],
            murk_depth: 0.0,
            reflects,
        };
        let waters = [
            water(1.0, 100.0, false),
            water(3.0, 100.0, true),
            water(2.0, 100.0, true),
            water(0.0, -100.0, true),
        ];
        let (surfaces, mirrors) = in_view(&View::new(&camera, 1.0), &waters);
        let heights: Vec<_> = surfaces.iter().map(|s| s.centre.y + 10.0).collect();
        assert_eq!((heights, mirrors), (vec![2.0, 3.0, 1.0], 2));
    }
}

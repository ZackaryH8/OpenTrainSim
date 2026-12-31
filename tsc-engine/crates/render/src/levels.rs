//! Where the game's levels of ground detail are: one window around the camera for each, twice as
//! wide as the one before, blended from the widest down. Spec: `tsc-spec/specs/terrain.md`,
//! "Levels".

use bytemuck::{Pod, Zeroable};
use glam::DVec3;

/// Levels from the finest, which covers 32 m, to the widest, which covers 4096 m.
pub(crate) const LEVELS: usize = 8;
/// Texels along a side of a level at the best quality of the original.
const SHELL: i32 = 1024;
/// Texels of the finest level per metre at that quality.
const PER_METRE: f64 = 32.0;
/// A window moves in steps of this many of its texels.
const STEP: i32 = 16;
/// How the detail picture repeats, per metre.
const DETAIL_PER_METRE: f64 = 0.24;

/// What the ground shader needs to know about the camera.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub(crate) struct Params {
    /// The middle of each level's window relative to the camera, east then north, two levels
    /// to a row.
    pub centres: [[f32; 4]; LEVELS / 2],
    /// Where in the detail picture the camera is, as a fraction of its repeat.
    pub detail_phase: [f32; 2],
    /// The finest level that is drawn, and how high the ground begins relative to the camera:
    /// only its image in water leaves any out.
    pub first: u32,
    pub floor: f32,
    /// What the widest level fades to, red, green, blue.
    pub distant: [f32; 4],
}

impl Params {
    pub(crate) fn new(eye: DVec3, distant: [f32; 3]) -> Self {
        let centres = window_centres(eye);
        Self {
            centres: std::array::from_fn(|row| {
                let [a, b] = [centres[2 * row], centres[2 * row + 1]];
                [a[0], a[1], b[0], b[1]]
            }),
            detail_phase: [eye.x, eye.z]
                .map(|metres| (metres * DETAIL_PER_METRE).rem_euclid(1.0) as f32),
            first: 0,
            floor: f32::MIN,
            distant: [distant[0], distant[1], distant[2], 1.0],
        }
    }
}

/// The middle of each level's window relative to `eye`, east then north. The game holds the
/// camera in 1/32 m, and a level's window starts at a multiple of 16 of its own texels, half a
/// shell before the camera.
fn window_centres(eye: DVec3) -> [[f32; 2]; LEVELS] {
    std::array::from_fn(|level| {
        let centre = |metres: f64| {
            let units = (metres * PER_METRE) as i32;
            let start = ((units >> level) - SHELL / 2) & !(STEP - 1);
            let texels = f64::from(start + SHELL / 2);
            texels * f64::from(1_u32 << level) / PER_METRE
        };
        [
            (centre(eye.x) - eye.x) as f32,
            (centre(eye.z) - eye.z) as f32,
        ]
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_follow_the_camera_in_steps() {
        let at = |x: f64, z: f64| window_centres(DVec3::new(x, 0.0, z));
        assert_eq!(at(0.0, 0.0), [[0.0; 2]; LEVELS]);
        // A finest-level step is 0.5 m: east of 1.3 the window is at 1 m, and south of 1.3 at 1.5 m.
        let level = at(1.3, -1.3);
        assert!((level[0][0] + 0.3).abs() < 1e-6 && (level[0][1] + 0.2).abs() < 1e-6);
        assert!((level[1][0] + 0.3).abs() < 1e-6);
        // Twice as wide, twice the step: the window of the third level is still at 0.
        assert!((level[2][0] + 1.3).abs() < 1e-6);
        // The camera is never further from the middle than a step and a texel of the level.
        for x in [-1000.3, -17.9, 0.4, 5000.7] {
            for (index, centre) in at(x, 0.0).iter().enumerate() {
                let step = f64::from(STEP + 1) * f64::from(1_u32 << index) / PER_METRE;
                assert!(f64::from(centre[0]).abs() <= step, "{x} {index}");
            }
        }
    }

    #[test]
    fn the_distant_colour_goes_to_the_shader_as_it_is() {
        let params = Params::new(DVec3::ZERO, [0.25, 0.5, 0.75]);
        assert_eq!(params.distant, [0.25, 0.5, 0.75, 1.0]);
        assert_eq!(size_of::<Params>(), 96);
    }

    #[test]
    fn the_detail_picture_repeats_every_four_and_a_sixth_metres() {
        let phase = |x: f64| Params::new(DVec3::new(x, 0.0, 0.0), [0.0; 3]).detail_phase[0];
        assert_eq!(phase(0.0), 0.0);
        assert!((phase(1.0) - 0.24).abs() < 1e-6);
        assert!((phase(25.0 / 6.0)).abs() < 1e-5 || (phase(25.0 / 6.0) - 1.0).abs() < 1e-5);
        assert!((phase(-1.0) - 0.76).abs() < 1e-6);
    }
}

//! Boxes that daylight does not get into, such as a tunnel's
//! (spec: `tsc-spec/specs/environment.md`, "Dark tunnels").

use bytemuck::{Pod, Zeroable};
use glam::{DVec3, Mat3, Vec3};

use crate::camera::View;

/// The most boxes that darken a frame; the nearest in view are chosen. The original has no limit.
// ASSUMPTION(Q151): more than this many are never in view.
pub(crate) const MAX_SHADES: usize = 64;

/// A box with less daylight in it. Lamps still light what is inside.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shade {
    pub centre: DVec3,
    /// Its whole width, height and length, each along the way that side points.
    pub sides: Mat3,
    /// Over how much of half of each side the darkness sets in, from the outside inwards.
    pub fades: Vec3,
    /// What is left of the ambient light in red, green and blue, and how far that replaces the
    /// daylight.
    pub colour: [f32; 4],
    /// Whether glass and wires stay as bright as outside.
    pub spares_glass: bool,
}

/// How a shade is laid out in the frame uniform (see `Shade` in `frame.wgsl`).
#[derive(Debug, Clone, Copy, Pod, Zeroable, Default, PartialEq)]
#[repr(C)]
pub(crate) struct GpuShade {
    /// From the space around the camera to the box, which goes from -0.5 to 0.5: a row for each
    /// of its sides.
    rows: [[f32; 4]; 3],
    /// One over each of the fades, and 1 if glass is spared.
    steepness_spares: [f32; 4],
    colour: [f32; 4],
}

impl GpuShade {
    fn new(shade: &Shade, eye: DVec3, ambient: [f32; 3]) -> Self {
        let inverse = shade.sides.inverse();
        let start = inverse * (eye - shade.centre).as_vec3();
        let steepness = shade.fades.max(Vec3::splat(1e-6)).recip();
        let lit = |[red, green, blue, share]: [f32; 4]| {
            let left = Vec3::from(ambient) * Vec3::new(red, green, blue);
            left.extend(share).to_array()
        };
        Self {
            rows: [0, 1, 2].map(|side| inverse.row(side).extend(start[side]).to_array()),
            steepness_spares: steepness
                .extend(f32::from(u8::from(shade.spares_glass)))
                .to_array(),
            colour: lit(shade.colour),
        }
    }
}

/// The nearest boxes in view, for the frame.
pub(crate) fn choose(
    view: &View,
    shades: &[Shade],
    ambient: [f32; 3],
) -> (u32, [GpuShade; MAX_SHADES]) {
    let near = |shade: &&Shade| {
        let sides = shade.sides;
        // A flat one has no inside.
        let volume = sides.determinant().abs();
        let radius = [sides.x_axis, sides.y_axis, sides.z_axis]
            .map(Vec3::length_squared)
            .iter()
            .sum::<f32>()
            .sqrt()
            / 2.0;
        let centre = (shade.centre - view.eye).as_vec3();
        (volume > 1e-6 && view.sees(centre, radius)).then(|| centre.length() - radius)
    };
    let mut seen: Vec<_> = shades
        .iter()
        .filter_map(|shade| Some((near(&shade)?, shade)))
        .collect();
    seen.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut chosen = [GpuShade::default(); MAX_SHADES];
    for (slot, (_, shade)) in chosen.iter_mut().zip(&seen) {
        *slot = GpuShade::new(shade, view.eye, ambient);
    }
    (seen.len().min(MAX_SHADES) as u32, chosen)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Camera;

    fn tunnel(z: f64) -> Shade {
        Shade {
            centre: DVec3::new(5000.0, 0.0, z),
            sides: Mat3::from_diagonal(Vec3::new(10.0, 8.0, 100.0)),
            fades: Vec3::new(0.0, 0.5, 0.25),
            colour: [0.5, 0.0, 0.0, 0.75],
            spares_glass: false,
        }
    }

    fn view() -> View {
        let camera = Camera {
            position: DVec3::new(5000.0, 0.0, 0.0),
            yaw: 0.0,
            pitch: 0.0,
            roll: 0.0,
            fov: 1.0,
        };
        View::new(&camera, 1.0)
    }

    #[test]
    fn a_place_is_measured_from_the_middle_in_sides() {
        let shade = GpuShade::new(&tunnel(80.0), DVec3::new(5000.0, 0.0, 0.0), [0.4; 3]);
        let at = |place: Vec3| shade.rows.map(|row| place.extend(1.0).dot(row.into()));
        assert_eq!(at(Vec3::new(0.0, 0.0, 80.0)), [0.0; 3]);
        let edge = at(Vec3::new(5.0, -4.0, 130.0));
        for (part, wanted) in edge.into_iter().zip([0.5, -0.5, 0.5]) {
            assert!((part - wanted).abs() < 1e-5);
        }
        // A fade of nothing is still a number.
        assert!(shade.steepness_spares.iter().all(|part| part.is_finite()));
        assert_eq!(shade.colour, [0.2, 0.0, 0.0, 0.75]);
    }

    #[test]
    fn the_ones_in_view_are_chosen_nearest_first() {
        let view = view();
        let ahead = view.ahead.z.signum() as f64;
        let shades = [
            tunnel(900.0 * ahead),
            tunnel(-900.0 * ahead),
            tunnel(200.0 * ahead),
        ];
        let (count, chosen) = choose(&view, &shades, [1.0; 3]);
        assert_eq!(count, 2);
        assert_eq!(chosen[0], GpuShade::new(&shades[2], view.eye, [1.0; 3]));
        let many = [tunnel(200.0 * ahead); MAX_SHADES + 1];
        assert_eq!(choose(&view, &many, [1.0; 3]).0, MAX_SHADES as u32);
    }
}

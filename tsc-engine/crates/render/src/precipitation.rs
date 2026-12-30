//! Falling rain and snow: quads placed by the shader in a box that goes round the camera but
//! stays put in the world, so that moving does not carry the drops along.

use bytemuck::{Pod, Zeroable};
use glam::{DVec3, Mat3, Vec3};

pub(crate) use draw::Particles;

mod draw;

/// What one particle looks like.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Shape {
    /// A thin line along the way it moves.
    #[default]
    Streak,
    /// A soft dot facing the camera.
    Flake,
    /// The picture of [`crate::Renderer::set_precipitation_picture`], facing the camera.
    Picture,
}

/// The rain or snow of one frame.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Precipitation {
    pub shape: Shape,
    /// How many there are in the whole box.
    pub count: u32,
    /// Half the box's side, metres.
    pub half_box: f32,
    /// How far the particles have moved since the start, metres in the world.
    pub drift: DVec3,
    /// The way they move, a unit vector.
    pub heading: Vec3,
    /// Width and height, metres.
    pub size: [f32; 2],
    /// Left, bottom, right and top of the picture.
    pub uv: [f32; 4],
    /// At the top and the bottom.
    pub alpha: [f32; 2],
    /// The least a particle is long (a streak) or wide, in pixels.
    pub min_pixels: f32,
}

/// A box no particle is drawn in, such as the vehicle the camera is in.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shelter {
    pub centre: DVec3,
    /// The directions of its sides.
    pub axes: Mat3,
    /// Half its size along each of them, metres.
    pub half: Vec3,
}

/// How far into the box of side `2 · half` the drift has got, as seen from `eye`, 0 to 1 on each
/// axis. Worked out in `f64`, so it stays exact far from the world's origin.
fn wrapped(drift: DVec3, eye: DVec3, half: f32) -> Vec3 {
    let side = f64::from(half) * 2.0;
    let past = (drift - eye) / side;
    (past - past.floor()).as_vec3()
}

#[derive(Clone, Copy, Pod, Zeroable)]
#[repr(C)]
struct Uniform {
    offset: [f32; 3],
    half_box: f32,
    heading: [f32; 3],
    min_pixels: f32,
    size: [f32; 2],
    alpha: [f32; 2],
    uv: [f32; 4],
    /// Relative to the camera.
    shelter: [f32; 3],
    shape: u32,
    /// The shelter's sides, each divided by its half size.
    sides: [[f32; 4]; 3],
}

fn uniform(rain: &Precipitation, eye: DVec3, shelter: Option<&Shelter>) -> Uniform {
    let (centre, sides) = match shelter {
        Some(shelter) => {
            let axes = [
                shelter.axes.x_axis,
                shelter.axes.y_axis,
                shelter.axes.z_axis,
            ];
            let half = shelter.half.to_array();
            (
                (shelter.centre - eye).as_vec3(),
                std::array::from_fn(|i| (axes[i].normalize_or_zero() / half[i]).extend(0.0)),
            )
        }
        // Too far off for anything to be in it.
        None => (Vec3::splat(1e9), [Vec3::X.extend(0.0); 3]),
    };
    Uniform {
        offset: wrapped(rain.drift, eye, rain.half_box).to_array(),
        half_box: rain.half_box,
        heading: rain.heading.to_array(),
        min_pixels: rain.min_pixels,
        size: rain.size,
        alpha: rain.alpha,
        uv: rain.uv,
        shelter: centre.to_array(),
        shape: rain.shape as u32,
        sides: sides.map(|side| side.to_array()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_box_stays_put_in_the_world() {
        let far = DVec3::new(1_000_000.0, 0.0, -2_000_000.0);
        // Moving a metre shifts the particles a metre the other way.
        let here = wrapped(DVec3::ZERO, far, 10.0);
        let there = wrapped(DVec3::ZERO, far + DVec3::X, 10.0);
        assert!(((here.x - there.x).rem_euclid(1.0) - 0.05).abs() < 1e-4);
        // A whole side brings them back, whichever way it is crossed.
        assert_eq!(wrapped(DVec3::ZERO, far + DVec3::X * 20.0, 10.0), here);
        assert_eq!(wrapped(DVec3::X * -20.0, far, 10.0), here);
        assert!(here.min_element() >= 0.0 && here.max_element() < 1.0);
    }

    #[test]
    fn a_shelter_is_measured_from_the_camera() {
        let shelter = Shelter {
            centre: DVec3::new(100.0, 2.0, 0.0),
            axes: Mat3::IDENTITY,
            half: Vec3::new(2.0, 4.0, 8.0),
        };
        let found = uniform(&Precipitation::default(), DVec3::X * 99.0, Some(&shelter));
        assert_eq!(found.shelter, [1.0, 2.0, 0.0]);
        assert_eq!(found.sides[2], [0.0, 0.0, 0.125, 0.0]);
    }
}

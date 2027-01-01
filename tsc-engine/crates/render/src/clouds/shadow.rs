//! The shadows that clouds throw on the ground: a picture of them from where the sun is.

use glam::{DVec3, Mat3, Mat4, Vec3, Vec4};

use super::draw::SHADOW_FORMAT;
use crate::renderer::picture;

/// Pixels along a side of the picture (`shadow-map-texture-size`).
const PIXELS: u32 = 1024;
/// How far from its middle it reaches, metres. Towards its edge the shadows fade.
const REACH: f32 = 10_000.0;
/// Seconds and metres of the camera's way after which it is drawn anew. In less, no cloud gets as
/// far as the next pixel.
const LASTS: f64 = 0.5;
const STRAY: f64 = 500.0;

/// The picture, and how it lies in the world.
pub(crate) struct CloudShadow {
    pub view: wgpu::TextureView,
    drawn: Option<Drawn>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Drawn {
    when: f64,
    middle: DVec3,
    /// Across the picture, up it, and towards the light.
    axes: Mat3,
}

impl Drawn {
    fn new(when: f64, middle: DVec3, towards: Vec3) -> Self {
        let towards = towards.normalize_or(Vec3::Y);
        let across = Vec3::Y.cross(towards).try_normalize().unwrap_or(Vec3::X);
        Self {
            when,
            middle,
            axes: Mat3::from_cols(across, towards.cross(across), towards),
        }
    }

    /// From places relative to its middle to clip space. Depth is not used: the shader makes it 0.
    fn matrix(&self) -> Mat4 {
        let row = |axis: Vec3| (axis / REACH).extend(0.0);
        let Mat3 { x_axis, y_axis, .. } = self.axes;
        Mat4::from_cols(row(x_axis), row(y_axis), Vec4::ZERO, Vec4::W).transpose()
    }

    fn rows(&self, eye: DVec3) -> [[f32; 4]; 2] {
        let off = (eye - self.middle).as_vec3();
        [self.axes.x_axis, -self.axes.y_axis].map(|axis| {
            let row = axis / (2.0 * REACH);
            row.extend(row.dot(off) + 0.5).to_array()
        })
    }
}

impl CloudShadow {
    pub fn new(device: &wgpu::Device) -> Self {
        Self {
            view: picture(device, (PIXELS, PIXELS), SHADOW_FORMAT, 1),
            drawn: None,
        }
    }

    /// Lets go of what is there.
    pub fn forget(&mut self) {
        self.drawn = None;
    }

    /// How to draw it anew at `when` seconds round `eye`, if it has to be: the axes of its view and
    /// the matrix from places relative to `eye`.
    pub fn renew(&mut self, when: f64, eye: DVec3, towards: Vec3) -> Option<(Mat3, Mat4)> {
        let new = Drawn::new(when, eye, towards);
        let lasts = self.drawn.is_some_and(|drawn| {
            (0.0..LASTS).contains(&(when - drawn.when))
                && drawn.middle.distance_squared(eye) < STRAY * STRAY
                && drawn.axes.z_axis.dot(new.axes.z_axis) > 0.999_99
        });
        if lasts {
            return None;
        }
        self.drawn = Some(new);
        Some((new.axes, new.matrix()))
    }

    /// The two rows that take a place relative to `eye` to one in the picture, 0 to 1. Without one
    /// everything lies at its edge, where there is no shadow.
    pub fn rows(&self, eye: DVec3) -> [[f32; 4]; 2] {
        self.drawn.map_or([[0.0; 4]; 2], |drawn| drawn.rows(eye))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_is_found_where_it_was_drawn() {
        let eye = DVec3::new(5000.0, 40.0, -900.0);
        let drawn = Drawn::new(0.0, eye, Vec3::new(0.3, 0.8, -0.5));
        let place = DVec3::new(6200.0, 0.0, 300.0);
        let clip = drawn.matrix() * (place - eye).as_vec3().extend(1.0);
        for eye in [eye, eye + DVec3::new(300.0, 2.0, 100.0)] {
            let off = (place - eye).as_vec3().extend(1.0);
            let [u, v] = drawn.rows(eye).map(|row| Vec4::from(row).dot(off));
            assert!((u - (clip.x + 1.0) / 2.0).abs() < 1e-5);
            assert!((v - (1.0 - clip.y) / 2.0).abs() < 1e-5);
        }
    }
}

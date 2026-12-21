use glam::camera::lh::{proj::directx::perspective_infinite_reverse, view::look_to_mat4};
use glam::{DVec3, Mat4, Vec3};

/// A free camera. With `yaw` and `pitch` 0 it looks along +Z, with +X to the right.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Camera {
    pub position: DVec3,
    /// Radians, positive to the right.
    pub yaw: f32,
    /// Radians, positive upwards.
    pub pitch: f32,
    /// Vertical field of view in radians.
    pub fov: f32,
}

impl Camera {
    const NEAR: f32 = 0.1;

    pub fn forward(&self) -> Vec3 {
        let (yaw_sin, yaw_cos) = self.yaw.sin_cos();
        let (pitch_sin, pitch_cos) = self.pitch.sin_cos();
        Vec3::new(yaw_sin * pitch_cos, pitch_sin, yaw_cos * pitch_cos)
    }

    pub fn right(&self) -> Vec3 {
        let (sin, cos) = self.yaw.sin_cos();
        Vec3::new(cos, 0.0, -sin)
    }

    pub fn up(&self) -> Vec3 {
        self.forward().cross(self.right())
    }

    /// The direction, of length 1, through the point `u`, `v` of a picture `aspect` times as
    /// wide as it is high: 0 to 1 from the left and from the bottom.
    pub fn ray(&self, u: f32, v: f32, aspect: f32) -> Vec3 {
        let half = (self.fov / 2.0).tan();
        let across = (2.0 * u - 1.0) * half * aspect;
        let up = (2.0 * v - 1.0) * half;
        (self.forward() + self.right() * across + self.up() * up).normalize()
    }

    /// From positions relative to the camera to clip space. Depth is 1 at the near plane
    /// and 0 at infinity, which keeps it precise at long range.
    pub(crate) fn view_projection(&self, aspect: f32) -> Mat4 {
        perspective_infinite_reverse(self.fov, aspect, Self::NEAR)
            * look_to_mat4(Vec3::ZERO, self.forward(), Vec3::Y)
    }
}

/// What a camera sees in one frame.
pub(crate) struct View {
    pub eye: DVec3,
    pub matrix: Mat4,
    /// Pointing inwards: left, right, bottom, top. The camera is on all of them.
    sides: [Vec3; 4],
}

impl View {
    pub fn new(camera: &Camera, aspect: f32) -> Self {
        let matrix = camera.view_projection(aspect);
        let [x, y, w] = [0, 1, 3].map(|row| matrix.row(row).truncate());
        Self {
            eye: camera.position,
            matrix,
            sides: [w + x, w - x, w + y, w - y].map(Vec3::normalize),
        }
    }

    /// Whether any part of a sphere may be in view. `centre` is relative to the camera.
    pub fn sees(&self, centre: Vec3, radius: f32) -> bool {
        self.sides.iter().all(|side| side.dot(centre) >= -radius)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn camera(yaw: f32, pitch: f32) -> Camera {
        Camera {
            position: DVec3::ZERO,
            yaw,
            pitch,
            fov: 1.0,
        }
    }

    #[test]
    fn x_is_right_y_is_up_and_z_is_ahead() {
        let matrix = camera(0.0, 0.0).view_projection(1.0);
        let point = matrix.project_point3(Vec3::new(1.0, 2.0, 10.0));
        assert!(point.x > 0.0 && point.y > point.x, "{point}");
        assert!(point.z > 0.0 && point.z < 1.0, "{point}");
    }

    #[test]
    fn nearer_points_have_more_depth() {
        let matrix = camera(0.0, 0.0).view_projection(1.0);
        let depth = |z| matrix.project_point3(Vec3::new(0.0, 0.0, z)).z;
        assert!((depth(Camera::NEAR) - 1.0).abs() < 1e-6);
        assert!(depth(1.0) > depth(1000.0) && depth(1000.0) > 0.0);
    }

    #[test]
    fn right_is_square_to_forward() {
        let camera = camera(0.7, 0.3);
        assert!(camera.forward().dot(camera.right()).abs() < 1e-6);
        let point = camera
            .view_projection(1.0)
            .project_point3(camera.forward() + camera.right());
        assert!(point.x > 0.0, "{point}");
    }

    #[test]
    fn a_ray_goes_through_the_point_of_the_picture() {
        let camera = camera(0.7, 0.3);
        assert!(camera.ray(0.5, 0.5, 2.0).distance(camera.forward()) < 1e-6);
        for (u, v) in [(0.0, 0.0), (0.9, 0.2), (0.25, 1.0)] {
            let point = camera
                .view_projection(16.0 / 9.0)
                .project_point3(camera.ray(u, v, 16.0 / 9.0) * 5.0);
            let shown = [(point.x + 1.0) / 2.0, (point.y + 1.0) / 2.0];
            assert!(
                (shown[0] - u).abs() < 1e-5 && (shown[1] - v).abs() < 1e-5,
                "{shown:?}"
            );
        }
    }

    #[test]
    fn only_what_is_ahead_is_seen() {
        let view = View::new(&camera(0.0, 0.0), 1.0);
        assert!(view.sees(Vec3::new(0.0, 0.0, 10.0), 1.0));
        assert!(!view.sees(Vec3::new(0.0, 0.0, -10.0), 1.0));
        assert!(!view.sees(Vec3::new(10.0, 0.0, 10.0), 1.0));
        assert!(view.sees(Vec3::new(10.0, 0.0, 10.0), 5.0));
        assert!(view.sees(Vec3::ZERO, 1.0));
    }
}

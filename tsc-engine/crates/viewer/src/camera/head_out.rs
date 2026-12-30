//! Leaning out of the cab window.

use std::f32::consts::PI;

use render::Camera;
use world::HeadOutCamera;

use super::{Arrow, BASE_FOV, Lens, PITCH_LIMIT, Scene, mounted, smooth};

#[derive(Debug, Clone, Default)]
pub struct HeadOut {
    left: bool,
    /// Radians from straight ahead, right and down.
    yaw: f32,
    pitch: f32,
    shown_yaw: f32,
    shown_pitch: f32,
    pub lens: Lens,
}

impl HeadOut {
    /// Leans out of the vehicle's primary side, looking forwards.
    pub fn start(&mut self, camera: &HeadOutCamera) {
        *self = Self {
            left: camera.primary_left,
            ..Self::default()
        };
    }

    /// Crosses from the primary side to the other one. False if it is on the other one already.
    pub fn other_side(&mut self, camera: &HeadOutCamera) -> bool {
        let primary = self.left == camera.primary_left;
        if primary {
            (self.left, self.yaw) = (!self.left, 0.0);
        }
        primary
    }

    pub fn pressed(&mut self, arrow: Arrow) {
        match arrow {
            Arrow::Left if !self.left => (self.left, self.yaw) = (true, 0.0),
            Arrow::Right if self.left => (self.left, self.yaw) = (false, 0.0),
            Arrow::Left | Arrow::Right => {}
            Arrow::Up => self.yaw = 0.0,
            Arrow::Down => (self.yaw, self.pitch) = (if self.left { -PI } else { PI }, 0.0),
        }
    }

    pub fn look(&mut self, x: f32, y: f32) {
        let scale = self.lens.scale(Lens::OUTSIDE);
        // Never into the cab.
        let (from, to) = if self.left { (-PI, 0.0) } else { (0.0, PI) };
        self.yaw = (self.yaw + x * scale).clamp(from, to);
        self.pitch = (self.pitch + y * scale).clamp(-PITCH_LIMIT, PITCH_LIMIT);
    }

    pub fn update(&mut self, seconds: f32, scene: &Scene) -> Option<Camera> {
        let vehicle = scene.vehicles.get(scene.driver)?;
        let camera = vehicle.head_out?;
        self.lens.advance(seconds, 0.75);
        self.shown_yaw = smooth(self.shown_yaw, self.yaw, seconds, 0.05);
        self.shown_pitch = smooth(self.shown_pitch, self.pitch, seconds, 0.05);
        let offset = if self.left { camera.left } else { camera.right };
        Some(mounted(
            vehicle,
            offset,
            [0.0, 0.0, 1.0],
            self.shown_yaw,
            self.shown_pitch,
            BASE_FOV * self.lens.scale(Lens::OUTSIDE),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camera::test::{scene, vehicle};
    use glam::Mat3;

    #[test]
    fn it_changes_sides_and_looks_back_outside_the_train() {
        let offsets = HeadOutCamera {
            primary_left: true,
            left: [-1.5, 2.6, 8.0],
            right: [1.5, 2.6, 8.0],
        };
        let mut car = vehicle(0.0, Mat3::IDENTITY);
        car.head_out = Some(offsets);
        let train = [car];
        let scene = scene(&train);
        let mut camera = HeadOut::default();
        camera.start(&offsets);
        camera.look(1.0, 0.0);
        assert_eq!(camera.yaw, 0.0, "no looking into the cab");
        camera.pressed(Arrow::Down);
        let shown = camera.update(10.0, &scene).unwrap();
        assert!(shown.position.x < 0.0 && shown.forward().z < -0.99);
        camera.pressed(Arrow::Right);
        let shown = camera.update(10.0, &scene).unwrap();
        assert!(shown.position.x > 0.0 && shown.forward().z > 0.99);
    }
}

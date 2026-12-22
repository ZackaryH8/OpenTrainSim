//! The free camera, which the arrows fly.

use std::f32::consts::FRAC_PI_2;

use glam::{DVec3, Vec3};
use render::Camera;

use super::{BASE_FOV, Held, Lens, Scene, smooth};

/// `MinSpeed` to `MaxSpeed` of `EditCamera001`, metres per second, as the height above the
/// terrain goes from `MinSpeedAltitude` to `MaxSpeedAltitude`.
const SPEED: [f32; 2] = [10.0, 100.0];
const SPEED_HEIGHT: [f32; 2] = [10.0, 100.0];
/// Metres above the terrain it is held between.
const HEIGHT: [f64; 2] = [1.0, 750.0];
/// Metres from the nearer end of the train, along the ground.
const REACH: f64 = 2000.0;

#[derive(Debug, Clone, Default)]
pub struct Free {
    position: DVec3,
    /// Radians, right and down.
    yaw: f32,
    pitch: f32,
    shown_yaw: f32,
    shown_pitch: f32,
    pub lens: Lens,
    /// Metres per second in the camera's axes: right, up, forwards.
    velocity: Vec3,
}

impl Free {
    pub fn place(&mut self, camera: &Camera) {
        *self = Self {
            position: camera.position,
            yaw: camera.yaw,
            pitch: -camera.pitch,
            shown_yaw: camera.yaw,
            shown_pitch: -camera.pitch,
            ..Self::default()
        };
    }

    pub fn look(&mut self, x: f32, y: f32) {
        let scale = self.lens.scale(Lens::OUTSIDE);
        self.yaw += x * scale;
        self.pitch = (self.pitch + y * scale).clamp(-FRAC_PI_2, FRAC_PI_2);
    }

    pub fn update(&mut self, seconds: f32, held: Held, scene: Option<&Scene>) -> Camera {
        self.lens.advance(seconds, 0.5);
        self.shown_yaw = smooth(self.shown_yaw, self.yaw, seconds, 0.03);
        self.shown_pitch = smooth(self.shown_pitch, self.pitch, seconds, 0.03);
        let camera = |position, this: &Self| Camera {
            position,
            yaw: this.shown_yaw,
            // Off the pole, so that the picture has an up.
            pitch: (-this.shown_pitch).clamp(super::DOWN, -super::DOWN),
            fov: BASE_FOV * this.lens.scale(Lens::OUTSIDE),
        };

        let ground = |at| scene.and_then(|scene| (scene.ground)(at));
        let above = ground(self.position).map_or(self.position.y, |g| self.position.y - g);
        let share = ((above as f32 - SPEED_HEIGHT[0]) / (SPEED_HEIGHT[1] - SPEED_HEIGHT[0]))
            .clamp(0.0, 1.0);
        let base = SPEED[0] + (SPEED[1] - SPEED[0]) * share;
        let (top, change) = if held.fast {
            (8.0 * base, 200.0 * base)
        } else {
            (base, 10.0 * base)
        };
        let lift = Held::axis(held.up, held.down);
        let wanted = Vec3::new(
            Held::axis(held.right, held.left),
            if held.ctrl { lift } else { 0.0 },
            if held.ctrl { 0.0 } else { lift },
        ) * top;
        let step = Vec3::splat(change * seconds);
        self.velocity += (wanted - self.velocity).clamp(-step, step);

        let looking = camera(self.position, self);
        let moved = looking.right() * self.velocity.x
            + looking.up() * self.velocity.y
            + looking.forward() * self.velocity.z;
        self.position += (moved * seconds).as_dvec3();

        if let Some(scene) = scene {
            self.position = near_train(self.position, scene);
            if let Some(ground) = ground(self.position) {
                self.position.y = self
                    .position
                    .y
                    .clamp(ground + HEIGHT[0], ground + HEIGHT[1]);
            }
        }
        camera(self.position, self)
    }
}

/// `position`, drawn in to within reach of the nearer end of the train.
fn near_train(position: DVec3, scene: &Scene) -> DVec3 {
    let ends = [scene.vehicles.first(), scene.vehicles.last()];
    let flat = DVec3::new(1.0, 0.0, 1.0);
    let Some(end) = ends
        .into_iter()
        .flatten()
        .map(|vehicle| vehicle.place.position)
        .min_by(|a, b| {
            let away = |end: DVec3| ((position - end) * flat).length_squared();
            away(*a).total_cmp(&away(*b))
        })
    else {
        return position;
    };
    let away = (position - end) * flat;
    if away.length() <= REACH {
        return position;
    }
    let drawn = end + away.normalize() * REACH;
    DVec3::new(drawn.x, position.y, drawn.z)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camera::test::{scene, vehicle};
    use glam::Mat3;

    fn at(position: DVec3) -> Free {
        let mut camera = Free::default();
        camera.place(&Camera {
            position,
            yaw: 0.0,
            pitch: 0.0,
            fov: BASE_FOV,
        });
        camera
    }

    #[test]
    fn it_flies_faster_higher_up_and_with_shift() {
        let mut held = Held {
            up: true,
            ..Held::default()
        };
        let mut low = at(DVec3::new(0.0, 2.0, 0.0));
        assert!((low.update(1.0, held, None).position.z - 10.0).abs() < 1e-4);
        let mut high = at(DVec3::new(0.0, 500.0, 0.0));
        assert!((high.update(1.0, held, None).position.z - 100.0).abs() < 1e-4);
        held.fast = true;
        let mut fast = at(DVec3::new(0.0, 2.0, 0.0));
        assert!((fast.update(1.0, held, None).position.z - 80.0).abs() < 1e-4);
    }

    #[test]
    fn it_stays_above_ground_and_near_the_train() {
        let train = [vehicle(0.0, Mat3::IDENTITY)];
        let scene = scene(&train);
        let mut camera = at(DVec3::new(0.0, -5.0, 9000.0));
        let shown = camera.update(0.0, Held::default(), Some(&scene));
        assert_eq!(shown.position, DVec3::new(0.0, 1.0, 2000.0));
    }
}

//! The free camera, which the arrows fly.

use std::f32::consts::FRAC_PI_2;

use glam::{DVec3, Vec3};
use render::Camera;

use super::{BASE_FOV, Held, Lens, Scene, angles, smooth};

/// `MinSpeed` to `MaxSpeed` of `EditCamera001`, metres per second, as the height above the
/// terrain goes from `MinSpeedAltitude` to `MaxSpeedAltitude`.
const SPEED: [f32; 2] = [10.0, 100.0];
const SPEED_HEIGHT: [f32; 2] = [10.0, 100.0];
/// The top speed of each velocity part, as a multiple of `V`.
const EXTRA: [f32; 2] = [1.0, 7.0];
/// Half the acceleration of a part, per metre per second of its top speed.
const ACCELERATION: f32 = 5.0;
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
    /// Metres per second in the camera's axes (right, up, forwards), of the two parts that
    /// Shift adds together: the first reaches `V`, the second a further `7·V`.
    velocity: [Vec3; 2],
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

    /// Goes somewhere else, looking the way it did.
    pub fn move_to(&mut self, position: DVec3) {
        self.position = position;
    }

    /// Looks at a point at once, and stops.
    pub fn turn_to(&mut self, point: DVec3) {
        let (yaw, pitch) = angles((point - self.position).as_vec3());
        (self.yaw, self.pitch) = (yaw, -pitch);
        (self.shown_yaw, self.shown_pitch) = (yaw, -pitch);
        self.velocity = [Vec3::ZERO; 2];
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
            roll: 0.0,
            fov: BASE_FOV * this.lens.scale(Lens::OUTSIDE),
        };

        let ground = |at| scene.and_then(|scene| (scene.ground)(at));
        let above = ground(self.position).map_or(self.position.y, |g| self.position.y - g);
        let share = ((above as f32 - SPEED_HEIGHT[0]) / (SPEED_HEIGHT[1] - SPEED_HEIGHT[0]))
            .clamp(0.0, 1.0);
        let base = SPEED[0] + (SPEED[1] - SPEED[0]) * share;
        let lift = Held::axis(held.up, held.down);
        let wanted = Vec3::new(
            Held::axis(held.right, held.left),
            if held.ctrl { lift } else { 0.0 },
            if held.ctrl { 0.0 } else { lift },
        );
        for (part, scale) in self.velocity.iter_mut().zip(EXTRA) {
            for axis in 0..3 {
                part[axis] = accelerate(part[axis], wanted[axis], base * scale, scale, seconds);
            }
        }
        // Shift takes the second part in or out at once, with no ramp.
        let velocity = self.velocity[0]
            + if held.fast {
                self.velocity[1]
            } else {
                Vec3::ZERO
            };

        let looking = camera(self.position, self);
        let moved = looking.right() * velocity.x
            + looking.up() * velocity.y
            + looking.forward() * velocity.z;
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

/// One axis of `cEditCameraUpdate::Accelerate`: speeds up or brakes at `2·ACCELERATION` times
/// the larger of `top` and the present speed (scaled), and never passes zero when braking.
fn accelerate(speed: f32, wanted: f32, top: f32, scale: f32, seconds: f32) -> f32 {
    let rate = 2.0 * ACCELERATION * top.max(scale * speed.abs());
    let next = if wanted != 0.0 {
        speed + wanted.signum() * rate * seconds
    } else if speed != 0.0 {
        let braked = speed - speed.signum() * rate * seconds;
        if braked * speed < 0.0 { 0.0 } else { braked }
    } else {
        0.0
    };
    next.clamp(-top, top)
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
            roll: 0.0,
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
    fn letting_go_of_shift_drops_to_normal_speed_at_once() {
        let mut held = Held {
            up: true,
            fast: true,
            ..Held::default()
        };
        let mut camera = at(DVec3::new(0.0, 2.0, 0.0));
        camera.update(1.0, held, None);
        held.fast = false;
        let before = camera.position.z;
        let after = camera.update(0.1, held, None).position.z;
        assert!((after - before - 1.0).abs() < 1e-4);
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

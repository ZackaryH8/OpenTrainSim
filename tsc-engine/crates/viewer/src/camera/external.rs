//! The external camera: it orbits a vehicle of the player's train.

use glam::{DVec3, Vec3};
use render::Camera;

use super::{BASE_FOV, Held, Lens, PITCH_LIMIT, Scene, Subject, Vehicle, smooth};

/// `MinTargetDistance` and `MaxTargetDistance` of `ExternalCamera001`, metres.
const MIN_DISTANCE: f32 = 3.0;
const MAX_DISTANCE: f32 = 100.0;
/// Metres per second the distance keys start at.
const ZOOM_SPEED: f32 = 7.0;
/// Seconds to blend to another vehicle.
const SWITCH: f32 = 0.5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    Front = 0,
    Rear = 1,
}

#[derive(Debug, Clone, Copy)]
struct Switch {
    /// The look-at point and heading being left.
    look_at: DVec3,
    heading: Vec3,
    seconds: f32,
}

#[derive(Debug, Clone)]
pub struct External {
    /// Radians from the vehicle's heading, and downwards.
    yaw: f32,
    pitch: f32,
    shown_yaw: f32,
    shown_pitch: f32,
    distance: f32,
    zoom_speed: f32,
    pub lens: Lens,
    end: End,
    /// The yaw and pitch last used on each end.
    kept: [Option<(f32, f32)>; 2],
    /// The vehicle looked at; `None` until the camera has been aimed.
    target: Option<usize>,
    /// A place looked at instead, for a scenario.
    place: Option<DVec3>,
    /// Where it looked last.
    last: Option<(DVec3, Vec3)>,
    switch: Option<Switch>,
}

impl Default for External {
    fn default() -> Self {
        Self {
            yaw: 0.5,
            pitch: 0.3,
            shown_yaw: 0.5,
            shown_pitch: 0.3,
            distance: 15.0,
            zoom_speed: ZOOM_SPEED,
            lens: Lens::default(),
            end: End::Front,
            kept: [None; 2],
            target: None,
            place: None,
            last: None,
            switch: None,
        }
    }
}

impl External {
    fn scale(&self) -> f32 {
        self.lens.scale(Lens::OUTSIDE)
    }

    pub fn look(&mut self, x: f32, y: f32) {
        self.yaw += x * self.scale();
        self.pitch = (self.pitch + y * self.scale()).clamp(-PITCH_LIMIT, PITCH_LIMIT);
    }

    /// The nearer or further key was let go.
    pub fn stop_zoom(&mut self) {
        self.zoom_speed = ZOOM_SPEED;
    }

    /// Looks at the vehicle at one end of a train of this many.
    pub fn aim(&mut self, end: End, vehicles: usize) {
        if end != self.end {
            self.kept[self.end as usize] = Some((self.yaw, self.pitch));
            if let Some((yaw, pitch)) = self.kept[end as usize] {
                (self.yaw, self.pitch) = (yaw, pitch);
                (self.shown_yaw, self.shown_pitch) = (yaw, pitch);
            }
            self.end = end;
        }
        self.retarget(match end {
            End::Front => 0,
            End::Rear => vehicles.saturating_sub(1),
        });
    }

    /// Looks at the next vehicle towards the front (-1) or the rear (1).
    pub fn step_target(&mut self, by: isize, vehicles: usize) {
        let Some(target) = self.target else { return };
        self.retarget(
            target
                .saturating_add_signed(by)
                .min(vehicles.saturating_sub(1)),
        );
    }

    /// Goes round something a scenario points out.
    pub fn follow(&mut self, subject: Subject) {
        match subject {
            Subject::Vehicle(index) => self.retarget(index),
            Subject::Point(point) => {
                self.place = Some(point);
                self.blend();
            }
        }
    }

    fn retarget(&mut self, next: usize) {
        if self.target == Some(next) && self.place.is_none() {
            return;
        }
        self.target = Some(next);
        self.place = None;
        self.blend();
    }

    /// Goes smoothly from what it looks at now to what it is to look at.
    fn blend(&mut self) {
        self.switch = self.last.map(|(look_at, heading)| Switch {
            look_at,
            heading,
            seconds: 0.0,
        });
    }

    pub fn update(&mut self, seconds: f32, held: Held, scene: &Scene) -> Option<Camera> {
        let target = *self.target.get_or_insert(scene.driver);
        let vehicle = scene
            .vehicles
            .get(target)
            .or_else(|| scene.vehicles.last())?;
        self.lens.advance(seconds, 0.5);
        self.apply(seconds, held);
        self.shown_yaw = smooth(self.shown_yaw, self.yaw, seconds, 0.05);
        self.shown_pitch = smooth(self.shown_pitch, self.pitch, seconds, 0.05);

        let mut look_at = vehicle.place.position + DVec3::Y * f64::from(vehicle.centre);
        let forward = vehicle.place.axes.z_axis;
        let mut heading = Vec3::new(forward.x, 0.0, forward.z).normalize_or(Vec3::Z);
        if let Some(place) = self.place {
            look_at = place;
        }
        if let Some(switch) = &mut self.switch {
            switch.seconds += seconds;
            let done = (switch.seconds / SWITCH).min(1.0);
            // A vehicle facing the other way is blended to as if it did not, and the yaw
            // takes up the half turn at the end, so the view does not swing round.
            let opposed = heading.dot(switch.heading) < 0.0;
            let towards = if opposed { -heading } else { heading };
            look_at = switch.look_at.lerp(look_at, f64::from(done));
            let blended = switch.heading.lerp(towards, done).normalize_or(towards);
            if done < 1.0 {
                heading = blended;
            } else {
                if opposed {
                    self.yaw += std::f32::consts::PI;
                    self.shown_yaw += std::f32::consts::PI;
                }
                self.switch = None;
            }
        }
        self.last = Some((look_at, heading));

        let mut camera = self.orbit(look_at, heading);
        if let Some(height) = lifted(camera.position, scene) {
            let mut at = camera.position;
            at.y = height;
            let away = at.distance(look_at) as f32;
            self.distance = away.max(self.distance).min(MAX_DISTANCE);
            let pitch = ((at.y - look_at.y) as f32).atan2(self.distance);
            if (pitch - self.shown_pitch).abs() > 0.001 {
                self.pitch = pitch;
                self.shown_pitch = smooth(self.shown_pitch, pitch, seconds, 0.05);
                camera = self.orbit(look_at, heading);
            } else {
                camera.position = at;
            }
        }
        Some(camera)
    }

    /// The camera `distance` back from the point it looks at.
    fn orbit(&self, look_at: DVec3, heading: Vec3) -> Camera {
        let mut camera = Camera {
            position: look_at,
            yaw: heading.x.atan2(heading.z) + self.shown_yaw,
            pitch: -self.shown_pitch,
            fov: BASE_FOV * self.scale(),
        };
        camera.position -= camera.forward().as_dvec3() * f64::from(self.distance);
        camera
    }

    fn apply(&mut self, seconds: f32, held: Held) {
        let k = if held.fast { 4.0 } else { 1.0 };
        let turn = 0.5 * k * seconds;
        if held.ctrl {
            self.pitch += Held::axis(held.up, held.down) * turn;
            return;
        }
        self.yaw += Held::axis(held.left, held.right) * turn;
        let step = k * self.zoom_speed * seconds;
        if held.up && self.distance > MIN_DISTANCE {
            self.distance -= step;
        }
        if held.down && self.distance < MAX_DISTANCE {
            self.distance += step;
        }
        if (held.up || held.down) && self.zoom_speed < 25.0 {
            self.zoom_speed += 7.5 * seconds;
        }
    }
}

/// The height the camera has to rise to, to be clear of the train or else of the ground.
fn lifted(at: DVec3, scene: &Scene) -> Option<f64> {
    // The first vehicle the camera is alongside decides.
    let beside = scene.vehicles.iter().find_map(|vehicle: &Vehicle| {
        let from = (at - vehicle.place.position).as_vec3();
        let along = from.dot(vehicle.place.axes.z_axis) + vehicle.length / 2.0;
        (along > 0.0 && along < vehicle.length).then_some((vehicle, from))
    });
    if let Some((vehicle, from)) = beside {
        let across = from.dot(vehicle.place.axes.x_axis) + vehicle.width / 2.0;
        let up = from.dot(vehicle.place.axes.y_axis);
        if across > 0.0 && across < vehicle.width && up > 0.0 && up < 6.0 {
            return Some(vehicle.place.position.y + 6.0);
        }
    }
    let floor = (scene.ground)(at)? + 1.0;
    (at.y < floor).then_some(floor)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camera::test::{scene, vehicle};
    use glam::Mat3;

    fn run(camera: &mut External, seconds: f32, held: Held, train: &[Vehicle]) -> Camera {
        camera
            .update(seconds, held, &scene(train))
            .expect("a camera")
    }

    #[test]
    fn it_starts_behind_to_one_side_and_above() {
        let train = [vehicle(0.0, Mat3::IDENTITY)];
        let camera = run(&mut External::default(), 0.0, Held::default(), &train);
        let from = camera.position - DVec3::new(0.0, 2.0, 0.0);
        assert!((from.length() - 15.0).abs() < 1e-4, "{from}");
        assert!(from.z < 0.0 && from.x < 0.0 && from.y > 0.0, "{from}");
        assert_eq!(camera.fov, BASE_FOV);
    }

    #[test]
    fn held_keys_zoom_faster_and_faster_and_stop_at_the_limits() {
        let train = [vehicle(0.0, Mat3::IDENTITY)];
        let mut camera = External::default();
        let out = Held {
            down: true,
            ..Held::default()
        };
        run(&mut camera, 0.1, out, &train);
        assert!((camera.distance - 15.7).abs() < 1e-4);
        assert!((camera.zoom_speed - 7.75).abs() < 1e-4);
        for _ in 0..200 {
            run(&mut camera, 0.1, out, &train);
        }
        assert!((MAX_DISTANCE..MAX_DISTANCE + 2.6).contains(&camera.distance));
        camera.stop_zoom();
        assert_eq!(camera.zoom_speed, ZOOM_SPEED);
    }

    #[test]
    fn what_is_shown_is_halfway_there_after_50_ms() {
        let train = [vehicle(0.0, Mat3::IDENTITY)];
        let mut camera = External::default();
        camera.look(0.4, 0.0);
        run(&mut camera, 0.05, Held::default(), &train);
        assert!((camera.shown_yaw - 0.7).abs() < 1e-5);
    }

    #[test]
    fn it_keeps_above_the_ground_and_the_train() {
        let train = [vehicle(0.0, Mat3::IDENTITY)];
        let mut camera = External::default();
        camera.look(0.0, -4.0);
        let low = run(&mut camera, 10.0, Held::default(), &train);
        assert!(low.position.y > 0.99, "{}", low.position);
        // Inside a vehicle behind the one looked at.
        let inside = DVec3::new(0.0, 3.0, -25.0);
        let cars = [train[0].clone(), vehicle(-21.0, Mat3::IDENTITY)];
        assert_eq!(lifted(inside, &scene(&cars)), Some(6.0));
        assert_eq!(lifted(DVec3::new(5.0, 3.0, -25.0), &scene(&cars)), None);
    }

    #[test]
    fn each_end_keeps_its_own_angles() {
        let mut camera = External::default();
        camera.aim(End::Front, 3);
        camera.look(1.0, 0.0);
        camera.aim(End::Rear, 3);
        assert_eq!((camera.target, camera.yaw), (Some(2), 1.5));
        camera.look(1.0, 0.0);
        camera.aim(End::Front, 3);
        assert_eq!((camera.target, camera.yaw), (Some(0), 1.5));
        camera.aim(End::Rear, 3);
        assert_eq!(camera.yaw, 2.5);
    }

    #[test]
    fn switching_to_a_turned_vehicle_does_not_swing_the_view() {
        let turned = Mat3::from_rotation_y(std::f32::consts::PI);
        let train = [vehicle(0.0, Mat3::IDENTITY), vehicle(-21.0, turned)];
        let mut camera = External::default();
        let before = run(&mut camera, 0.0, Held::default(), &train);
        camera.step_target(1, 2);
        run(&mut camera, 0.25, Held::default(), &train);
        let after = run(&mut camera, 0.3, Held::default(), &train);
        assert!(before.forward().dot(after.forward()) > 0.999);
        assert!((before.position.z - 21.0 - after.position.z).abs() < 0.01);
    }
}

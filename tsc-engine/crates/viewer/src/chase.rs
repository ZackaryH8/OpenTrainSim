//! The external camera: it orbits a vehicle of the player's train
//! (tsc-spec/specs/camera-input.md).

use glam::{DVec3, Vec3};
use render::{Camera, Placement};

const MIN_DISTANCE: f32 = 3.0;
const MAX_DISTANCE: f32 = 100.0;
/// Radians of pitch the mouse and joystick stop at.
const PITCH_LIMIT: f32 = 1.31;
const ZOOM_SPEED: f32 = 7.0;
/// Seconds to blend to another vehicle.
const SWITCH: f32 = 0.5;

/// A vehicle of the train, as the camera sees it.
#[derive(Debug, Clone, Copy)]
pub struct Vehicle {
    pub place: Placement,
    /// Metres up from the origin to the point looked at.
    pub centre: f32,
    /// The collision box, metres.
    pub width: f32,
    pub length: f32,
}

/// Which camera keys are held.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Keys {
    pub nearer: bool,
    pub further: bool,
    pub left: bool,
    pub right: bool,
    pub fast: bool,
    pub modifier: bool,
}

#[derive(Debug, Clone, Copy)]
struct Switch {
    /// The look-at point and heading being left.
    look_at: DVec3,
    heading: Vec3,
    seconds: f32,
}

#[derive(Debug, Clone)]
pub struct ChaseCamera {
    yaw: f32,
    pitch: f32,
    shown_yaw: f32,
    shown_pitch: f32,
    distance: f32,
    zoom_speed: f32,
    lens: f32,
    shown_lens: f32,
    /// The vehicle looked at; `None` until the first update.
    target: Option<usize>,
    /// Where it looked last.
    last: (DVec3, Vec3),
    switch: Option<Switch>,
}

impl Default for ChaseCamera {
    fn default() -> Self {
        Self {
            yaw: 0.5,
            pitch: 0.3,
            shown_yaw: 0.5,
            shown_pitch: 0.3,
            distance: 15.0,
            zoom_speed: ZOOM_SPEED,
            lens: 0.0,
            shown_lens: 0.0,
            target: None,
            last: (DVec3::ZERO, Vec3::Z),
            switch: None,
        }
    }
}

impl ChaseCamera {
    /// The mouse moved with the look button held, in mouse units.
    pub fn look(&mut self, x: f32, y: f32, fast: bool) {
        let speed = self.sensitivity() * if fast { 0.016 } else { 0.004 };
        self.yaw += x * speed;
        self.pitch = (self.pitch + y * speed).clamp(-PITCH_LIMIT, PITCH_LIMIT);
    }

    /// The mouse wheel turned, 120 units a notch; positive zooms in.
    pub fn wheel(&mut self, units: f32) {
        self.lens = (self.lens + units * 0.001).clamp(0.0, 1.0);
    }

    /// The nearer or further key was let go.
    pub fn stop_zoom(&mut self) {
        self.zoom_speed = ZOOM_SPEED;
    }

    /// Looks at the next vehicle towards the front (-1) or the rear (1).
    pub fn step_target(&mut self, by: isize, vehicles: usize) {
        let Some(target) = self.target else { return };
        let next = target
            .saturating_add_signed(by)
            .min(vehicles.saturating_sub(1));
        if next != target {
            self.target = Some(next);
            self.switch = Some(Switch {
                look_at: self.last.0,
                heading: self.last.1,
                seconds: 0.0,
            });
        }
    }

    fn sensitivity(&self) -> f32 {
        0.9 * (1.0 - self.shown_lens).powi(2) + 0.1
    }

    /// Where the camera is after `seconds`. `driver` is the vehicle looked at first, `ground`
    /// the terrain height at a place, `fov` the field of view with the lens all the way out.
    pub fn update(
        &mut self,
        seconds: f32,
        keys: Keys,
        vehicles: &[Vehicle],
        driver: usize,
        ground: impl Fn(DVec3) -> Option<f64>,
        fov: f32,
    ) -> Option<Camera> {
        let target = *self.target.get_or_insert(driver);
        let vehicle = vehicles.get(target).or_else(|| vehicles.last())?;
        self.shown_lens += (self.lens - self.shown_lens).clamp(-0.5 * seconds, 0.5 * seconds);
        self.apply(seconds, keys);
        let keep = 0.5_f32.powf(seconds / 0.05);
        self.shown_yaw = self.yaw - (self.yaw - self.shown_yaw) * keep;
        self.shown_pitch = self.pitch - (self.pitch - self.shown_pitch) * keep;

        let mut look_at = vehicle.place.position + DVec3::Y * f64::from(vehicle.centre);
        let forward = vehicle.place.axes.z_axis;
        let mut heading = Vec3::new(forward.x, 0.0, forward.z).normalize_or(Vec3::Z);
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
        self.last = (look_at, heading);

        let mut camera = self.orbit(look_at, heading, fov);
        if let Some(height) = lifted(camera.position, vehicles, &ground) {
            let mut at = camera.position;
            at.y = height;
            let away = at.distance(look_at) as f32;
            self.distance = away.max(self.distance).min(MAX_DISTANCE);
            let pitch = ((at.y - look_at.y) as f32).atan2(self.distance);
            if (pitch - self.shown_pitch).abs() > 0.001 {
                self.pitch = pitch;
                self.shown_pitch = pitch - (pitch - self.shown_pitch) * keep;
                camera = self.orbit(look_at, heading, fov);
            } else {
                camera.position = at;
            }
        }
        Some(camera)
    }

    /// The camera `distance` back from the point it looks at.
    fn orbit(&self, look_at: DVec3, heading: Vec3, fov: f32) -> Camera {
        let mut camera = Camera {
            position: look_at,
            yaw: heading.x.atan2(heading.z) + self.shown_yaw,
            pitch: -self.shown_pitch,
            fov: fov * self.sensitivity(),
        };
        camera.position -= camera.forward().as_dvec3() * f64::from(self.distance);
        camera
    }

    fn apply(&mut self, seconds: f32, keys: Keys) {
        let k = if keys.fast { 4.0 } else { 1.0 };
        let turn = 0.5 * k * seconds;
        let axis = |plus: bool, minus: bool| f32::from(i8::from(plus) - i8::from(minus));
        if keys.modifier {
            self.pitch += axis(keys.nearer, keys.further) * turn;
            return;
        }
        self.yaw += axis(keys.left, keys.right) * turn;
        let step = k * self.zoom_speed * seconds;
        if keys.nearer && self.distance > MIN_DISTANCE {
            self.distance -= step;
        }
        if keys.further && self.distance < MAX_DISTANCE {
            self.distance += step;
        }
        if (keys.nearer || keys.further) && self.zoom_speed < 25.0 {
            self.zoom_speed += 7.5 * seconds;
        }
    }
}

/// The height the camera has to rise to, to be clear of the train or else of the ground.
fn lifted(at: DVec3, vehicles: &[Vehicle], ground: &impl Fn(DVec3) -> Option<f64>) -> Option<f64> {
    // The first vehicle the camera is alongside decides.
    let beside = vehicles.iter().find_map(|vehicle| {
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
    let floor = ground(at)? + 1.0;
    (at.y < floor).then_some(floor)
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Mat3;

    fn vehicle(z: f64, axes: Mat3) -> Vehicle {
        Vehicle {
            place: Placement {
                position: DVec3::new(0.0, 0.0, z),
                axes,
            },
            centre: 2.0,
            width: 2.8,
            length: 20.0,
        }
    }

    fn flat(_: DVec3) -> Option<f64> {
        Some(0.0)
    }

    fn run(camera: &mut ChaseCamera, seconds: f32, keys: Keys, train: &[Vehicle]) -> Camera {
        camera
            .update(seconds, keys, train, 0, flat, 1.0)
            .expect("a camera")
    }

    #[test]
    fn it_starts_behind_to_one_side_and_above() {
        let train = [vehicle(0.0, Mat3::IDENTITY)];
        let camera = run(&mut ChaseCamera::default(), 0.0, Keys::default(), &train);
        let from = camera.position - DVec3::new(0.0, 2.0, 0.0);
        assert!((from.length() - 15.0).abs() < 1e-4, "{from}");
        assert!(from.z < 0.0 && from.x < 0.0 && from.y > 0.0, "{from}");
        assert_eq!(camera.fov, 1.0);
    }

    #[test]
    fn held_keys_zoom_faster_and_faster_and_stop_at_the_limits() {
        let train = [vehicle(0.0, Mat3::IDENTITY)];
        let mut camera = ChaseCamera::default();
        let out = Keys {
            further: true,
            ..Keys::default()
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
        let mut camera = ChaseCamera::default();
        camera.look(100.0, 0.0, false);
        run(&mut camera, 0.05, Keys::default(), &train);
        assert!(
            (camera.shown_yaw - 0.7).abs() < 1e-5,
            "{}",
            camera.shown_yaw
        );
    }

    #[test]
    fn it_keeps_above_the_ground_and_the_train() {
        let train = [vehicle(0.0, Mat3::IDENTITY)];
        let mut camera = ChaseCamera::default();
        camera.look(0.0, -1000.0, false);
        let low = run(&mut camera, 10.0, Keys::default(), &train);
        assert!(low.position.y > 0.99, "{}", low.position);
        // Inside a vehicle behind the one looked at.
        let inside = DVec3::new(0.0, 3.0, -25.0);
        let cars = [train[0], vehicle(-21.0, Mat3::IDENTITY)];
        assert_eq!(lifted(inside, &cars, &flat), Some(6.0));
        assert_eq!(lifted(DVec3::new(5.0, 3.0, -25.0), &cars, &flat), None);
    }

    #[test]
    fn switching_to_a_turned_vehicle_does_not_swing_the_view() {
        let turned = Mat3::from_rotation_y(std::f32::consts::PI);
        let train = [vehicle(0.0, Mat3::IDENTITY), vehicle(-21.0, turned)];
        let mut camera = ChaseCamera::default();
        let before = run(&mut camera, 0.0, Keys::default(), &train);
        camera.step_target(1, 2);
        run(&mut camera, 0.25, Keys::default(), &train);
        let after = run(&mut camera, 0.3, Keys::default(), &train);
        assert!(before.forward().dot(after.forward()) > 0.999);
        assert!((before.position.z - 21.0 - after.position.z).abs() < 0.01);
    }
}

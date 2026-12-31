//! The external camera: it orbits a vehicle of the player's train.

use glam::{DVec3, Vec3};
use render::Camera;

use super::outside::turned;
use super::{BASE_FOV, Held, Lens, PITCH_LIMIT, Scene, Subject, Vehicle, smooth};

/// `MinTargetDistance` and `MaxTargetDistance` of `ExternalCamera001`, metres.
const MIN_DISTANCE: f32 = 3.0;
const MAX_DISTANCE: f32 = 100.0;
/// Metres per second the distance keys start at.
const ZOOM_SPEED: f32 = 7.5;
/// Seconds to blend to another vehicle.
const SWITCH: f32 = 0.5;

/// An end of the train's list of vehicles; which key shows which is up to the player's vehicle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    Front = 0,
    Rear = 1,
}

/// How the heading being left is blended from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Turn {
    /// Not looked at yet.
    Undecided,
    /// The angles were remembered for the new vehicle, so already go by its heading.
    Remembered,
    Same,
    /// The new vehicle faces the other way, and the yaw has taken up the half turn.
    Turned,
}

/// A blend away from a vehicle, or a place looked at beside it.
#[derive(Debug, Clone, Copy)]
struct Switch {
    from: usize,
    place: Option<DVec3>,
    turn: Turn,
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
    /// The yaw and pitch last used on each end.
    kept: [Option<(f32, f32)>; 2],
    /// The vehicle looked at; `None` until the camera has been aimed.
    target: Option<usize>,
    /// A place looked at instead, for a scenario.
    place: Option<DVec3>,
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
            kept: [None; 2],
            target: None,
            place: None,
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

    /// The camera comes into use. The first time it is on the player's vehicle.
    pub fn start(&mut self, driver: usize) {
        self.target.get_or_insert(driver);
        (self.shown_yaw, self.shown_pitch) = (self.yaw, self.pitch);
        self.switch = None;
    }

    /// Looks at the vehicle at one end of a train of this many, not while it goes to another.
    pub fn aim(&mut self, end: End, vehicles: usize) {
        if self.switch.is_none() {
            let next = match end {
                End::Front => 0,
                End::Rear => vehicles.saturating_sub(1),
            };
            self.retarget(next, vehicles);
        }
    }

    /// Looks at the next vehicle towards the front (-1) or the rear (1).
    fn step_target(&mut self, by: isize, vehicles: usize) {
        if self.switch.is_none()
            && let Some(target) = self.target
        {
            let last = vehicles.saturating_sub(1);
            self.retarget(target.saturating_add_signed(by).min(last), vehicles);
        }
    }

    /// Goes round something a scenario points out.
    pub fn follow(&mut self, subject: Subject, vehicles: usize) {
        match subject {
            Subject::Vehicle(index) => self.retarget(index, vehicles),
            Subject::Point(point) => {
                self.blend();
                self.place = Some(point);
            }
        }
    }

    /// Goes to another vehicle. One at an end of the train keeps its angles for when the camera
    /// comes back to it.
    fn retarget(&mut self, next: usize, vehicles: usize) {
        if self.target == Some(next) && self.place.is_none() {
            return;
        }
        let end = |vehicle: usize| match vehicle {
            0 => Some(End::Front),
            _ if vehicle + 1 == vehicles => Some(End::Rear),
            _ => None,
        };
        self.blend();
        let old = self.target.replace(next).filter(|&old| old != next);
        self.place = None;
        let Some(old) = old else { return };
        if let Some(end) = end(old) {
            self.kept[end as usize] = Some((self.yaw, self.pitch));
        }
        if let Some((yaw, pitch)) = end(next).and_then(|end| self.kept[end as usize]) {
            (self.yaw, self.pitch) = (yaw, pitch);
            (self.shown_yaw, self.shown_pitch) = (yaw, pitch);
            if let Some(switch) = &mut self.switch {
                switch.turn = Turn::Remembered;
            }
        }
    }

    /// Goes smoothly from what it looks at now to what it is about to be given.
    fn blend(&mut self) {
        self.switch = self.target.map(|from| Switch {
            from,
            place: self.place,
            turn: Turn::Undecided,
            seconds: 0.0,
        });
    }

    pub fn update(&mut self, seconds: f32, held: Held, scene: &Scene) -> Option<Camera> {
        let target = *self.target.get_or_insert(scene.driver);
        if held.ctrl && held.left != held.right {
            // Left goes towards the rear as the player's vehicle faces, on and on while held.
            let back = held.left != turned(scene, scene.driver);
            self.step_target(if back { 1 } else { -1 }, scene.vehicles.len());
        }
        let target = self.target.unwrap_or(target);
        let at = |index: usize| {
            let vehicle = scene.vehicles.get(index);
            vehicle.or_else(|| scene.vehicles.last()).map(sight)
        };
        let (mut look_at, mut heading) = at(target)?;
        self.lens.advance(seconds, 0.5);
        self.apply(seconds, held);
        self.shown_yaw = smooth(self.shown_yaw, self.yaw, seconds, 0.05);
        self.shown_pitch = smooth(self.shown_pitch, self.pitch, seconds, 0.05);

        if let Some(place) = self.place {
            look_at = place;
        }
        if let Some(mut switch) = self.switch {
            // Both ends of the blend move with their vehicles.
            let (left, mut facing) = at(switch.from)?;
            // A vehicle facing the other way is blended to as if it did not, the yaw taking up
            // the half turn, so the view does not swing round. Remembered angles stand
            // (DIFFERENCES D04).
            if switch.turn == Turn::Undecided {
                switch.turn = if heading.dot(facing) < 0.0 {
                    self.yaw += std::f32::consts::PI;
                    self.shown_yaw += std::f32::consts::PI;
                    Turn::Turned
                } else {
                    Turn::Same
                };
            }
            match switch.turn {
                Turn::Remembered => facing = heading,
                Turn::Turned => facing = -facing,
                Turn::Same | Turn::Undecided => {}
            }
            switch.seconds += seconds;
            let done = (switch.seconds / SWITCH).min(1.0);
            look_at = switch.place.unwrap_or(left).lerp(look_at, f64::from(done));
            if done < 1.0 {
                heading = facing.lerp(heading, done).normalize_or(heading);
            }
            self.switch = (done < 1.0).then_some(switch);
        }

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
            roll: 0.0,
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

/// The point of a vehicle looked at, and the way the vehicle faces, flattened.
fn sight(vehicle: &Vehicle) -> (DVec3, Vec3) {
    let forward = vehicle.place.axes.z_axis;
    (
        vehicle.place.position + DVec3::Y * f64::from(vehicle.centre),
        Vec3::new(forward.x, 0.0, forward.z).normalize_or(Vec3::Z),
    )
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
        assert!((camera.distance - 15.75).abs() < 1e-4);
        assert!((camera.zoom_speed - 8.25).abs() < 1e-4);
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

    /// On this vehicle of a train of three, at once.
    fn aim(camera: &mut External, end: End) {
        camera.aim(end, 3);
        camera.switch = None;
    }

    #[test]
    fn each_end_keeps_its_own_angles() {
        let mut camera = External::default();
        camera.start(0);
        aim(&mut camera, End::Front);
        camera.look(1.0, 0.0);
        aim(&mut camera, End::Rear);
        assert_eq!((camera.target, camera.yaw), (Some(2), 1.5));
        camera.look(1.0, 0.0);
        aim(&mut camera, End::Front);
        assert_eq!((camera.target, camera.yaw), (Some(0), 1.5));
        // Leaving and coming to an end a vehicle at a time is the same.
        camera.step_target(1, 3);
        camera.switch = None;
        camera.look(3.0, 0.0);
        camera.step_target(1, 3);
        assert_eq!((camera.target, camera.yaw), (Some(2), 2.5));
    }

    #[test]
    fn the_first_look_is_from_the_players_vehicle() {
        // In front: the start angles are the front's when the rear is looked at first.
        let mut camera = External::default();
        camera.start(0);
        aim(&mut camera, End::Rear);
        camera.look(1.0, 0.0);
        aim(&mut camera, End::Front);
        assert_eq!((camera.target, camera.yaw), (Some(0), 0.5));
        // In the middle: the front has none of its own.
        let mut camera = External::default();
        camera.start(1);
        aim(&mut camera, End::Rear);
        camera.look(1.0, 0.0);
        aim(&mut camera, End::Front);
        assert_eq!((camera.target, camera.yaw), (Some(0), 1.5));
    }

    #[test]
    fn another_vehicle_has_to_wait_for_the_last() {
        let train = [0.0, -21.0, -42.0].map(|z| vehicle(z, Mat3::IDENTITY));
        let mut camera = External::default();
        let on = Held {
            ctrl: true,
            left: true,
            ..Held::default()
        };
        run(&mut camera, 0.25, on, &train);
        assert_eq!(camera.target, Some(1));
        camera.aim(End::Front, 3);
        assert_eq!(camera.target, Some(1));
        run(&mut camera, 0.25, on, &train);
        assert_eq!(camera.target, Some(1));
        // Still held.
        run(&mut camera, 0.25, on, &train);
        assert_eq!(camera.target, Some(2));
    }

    #[test]
    fn going_between_turned_ends_keeps_each_view() {
        let turned = Mat3::from_rotation_y(std::f32::consts::PI);
        let train = [vehicle(0.0, Mat3::IDENTITY), vehicle(-21.0, turned)];
        let mut camera = External::default();
        let mut views = Vec::new();
        for end in [End::Front, End::Rear].repeat(3) {
            camera.aim(end, 2);
            run(&mut camera, 0.0, Held::default(), &train);
            views.push(run(&mut camera, 1.0, Held::default(), &train));
        }
        for later in &views[1..] {
            assert!(views[0].forward().dot(later.forward()) > 0.999);
        }
    }

    #[test]
    fn a_switch_goes_with_a_moving_train() {
        let at = |z| {
            [
                vehicle(z, Mat3::IDENTITY),
                vehicle(z - 21.0, Mat3::IDENTITY),
            ]
        };
        let mut camera = External::default();
        camera.start(0);
        let before = run(&mut camera, 0.0, Held::default(), &at(0.0));
        camera.aim(End::Rear, 2);
        // Halfway through, with the train 100 m further on.
        let halfway = run(&mut camera, 0.25, Held::default(), &at(100.0));
        assert!((halfway.position.z - before.position.z - 89.5).abs() < 0.01);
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

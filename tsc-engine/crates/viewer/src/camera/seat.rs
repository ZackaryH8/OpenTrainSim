//! The cab and passenger cameras: a head turning at a viewpoint inside a vehicle.

use std::f32::consts::{PI, TAU};

use glam::{Mat4, Vec3, Vec4};
use render::Camera;
use world::{CabCamera, Viewpoint};

use super::head::Head;
use super::{
    BASE_FOV, Held, Lens, Scene, Step, Vehicle, angles, blueprint_angles, half_turn, mounted,
};

/// The most a seated head pitches, radians.
const PITCH_MOST: f32 = 1.47;
/// Seconds the head takes from one viewpoint to the next.
const GLIDE: f32 = 0.6;

type Which = fn(&Vehicle) -> Option<&CabCamera>;

/// On the way to another viewpoint.
#[derive(Debug, Clone, Copy)]
struct Glide {
    to: usize,
    seconds: f32,
    /// The lens when it set off. It ends all the way out.
    lens: f32,
}

/// Turning where a scenario says.
#[derive(Debug, Clone, Copy)]
struct Turn {
    /// A point of the vehicle, metres in its axes; `None` for straight ahead.
    to: Option<Vec3>,
    /// The lens at the end.
    zoom: f32,
    /// Seconds it takes, and has taken.
    seconds: f32,
    passed: f32,
    /// Seconds it keeps looking there.
    stay: f32,
    /// The yaw, pitch and lens when it set off.
    from: [f32; 3],
}

#[derive(Debug, Clone, Default)]
pub struct Seat {
    pub vehicle: usize,
    /// In the cab at the vehicle's back.
    turned: bool,
    /// The viewpoint, in the order of the camera's list.
    at: usize,
    glide: Option<Glide>,
    turning: Option<Turn>,
    /// Radians from the viewpoint's direction, right and down.
    yaw: f32,
    pitch: f32,
    pub lens: Lens,
    head: Head,
    /// The limits and field of view range of the viewpoint shown last, for the mouse.
    turn: [f32; 2],
    fov: [f32; 2],
}

impl Seat {
    /// Forgets how the head was moving.
    pub fn settle(&mut self) {
        self.head = Head::default();
    }

    /// Sits down in `vehicle`, looking straight ahead.
    pub fn sit(&mut self, vehicle: usize) {
        *self = Self {
            vehicle,
            turn: self.turn,
            fov: self.fov,
            ..Self::default()
        };
    }

    /// Sits down in another cab, if this is not the one.
    pub fn change_to(&mut self, vehicle: usize, turned: bool) {
        if (self.vehicle, self.turned) != (vehicle, turned) {
            self.sit(vehicle);
            self.turned = turned;
        }
    }

    /// Turns to a point of the vehicle in `seconds`, and keeps looking there for `stay`.
    pub fn look_at(&mut self, point: Vec3, seconds: f32, stay: f32, zoom: f32) {
        self.turning = Some(Turn {
            to: Some(point),
            zoom: zoom.clamp(0.0, 1.0),
            seconds,
            passed: 0.0,
            stay,
            from: [self.yaw, self.pitch, self.lens.shown],
        });
    }

    /// Turns back to the viewpoint's own direction in `seconds`.
    pub fn look_ahead(&mut self, seconds: f32) {
        self.turning = Some(Turn {
            to: None,
            zoom: 0.0,
            seconds,
            passed: 0.0,
            stay: 0.0,
            from: [self.yaw, self.pitch, self.lens.shown],
        });
    }

    /// A tick of turning, at an even pace.
    fn turn_head(&mut self, seconds: f32, viewpoint: &Viewpoint) {
        let Some(turn) = &mut self.turning else {
            return;
        };
        turn.passed += seconds;
        let share = (turn.passed / turn.seconds.max(1e-3)).min(1.0);
        let wanted = turn.to.map_or([0.0; 2], |point| {
            let offset = Vec3::from(viewpoint.offset);
            let (yaw, pitch) = angles(point - offset);
            let own = blueprint_angles(Vec3::from(viewpoint.direction));
            [yaw - own.0, own.1 - pitch]
        });
        let mix = |a: f32, b: f32| a + (b - a) * share;
        self.yaw = mix(turn.from[0], wanted[0]);
        self.pitch = mix(turn.from[1], wanted[1]);
        let zoom = mix(turn.from[2], turn.zoom);
        (self.lens.wanted, self.lens.shown) = (zoom, zoom);
        if turn.passed >= turn.seconds + turn.stay {
            self.turning = None;
        }
    }

    pub fn look(&mut self, x: f32, y: f32) {
        if self.glide.is_some() || self.turning.is_some() {
            return;
        }
        let scale = self.lens.scale(self.fov);
        let [sideways, vertical] = self.turn;
        self.yaw += x * scale;
        self.yaw = if sideways < PI {
            self.yaw.clamp(-sideways, sideways)
        } else {
            (self.yaw + PI).rem_euclid(TAU) - PI
        };
        let limit = vertical.min(PITCH_MOST);
        self.pitch = (self.pitch + y * scale).clamp(-limit, limit);
    }

    /// Sets off for the next viewpoint of the ring (1) or the one before (-1). Does nothing on
    /// the way to one.
    pub fn change_viewpoint(&mut self, by: isize, scene: &Scene, which: Which) {
        let Some(camera) = scene.vehicles.get(self.vehicle).and_then(which) else {
            return;
        };
        let count = camera.viewpoints.len();
        if count < 2 || self.glide.is_some() {
            return;
        }
        let from = self.at.min(count - 1);
        let to = (from as isize + by).rem_euclid(count as isize) as usize;
        let ([into, _], [_, out]) = if by > 0 {
            (camera.viewpoints[to].glides, camera.viewpoints[from].glides)
        } else {
            (camera.viewpoints[from].glides, camera.viewpoints[to].glides)
        };
        self.at = from;
        if into || out {
            self.glide = Some(Glide {
                to,
                seconds: 0.0,
                lens: self.lens.shown,
            });
        } else {
            self.arrive(to);
        }
    }

    /// At a viewpoint, looking its own way.
    fn arrive(&mut self, at: usize) {
        *self = Self {
            at,
            vehicle: self.vehicle,
            turned: self.turned,
            head: self.head,
            turn: self.turn,
            fov: self.fov,
            ..Self::default()
        };
    }

    /// Moves to the next vehicle with a passenger view, towards the front (-1) or rear (1).
    pub fn walk(&mut self, by: isize, scene: &Scene) {
        let mut at = self.vehicle;
        while let Some(next) = at.checked_add_signed(by) {
            let Some(vehicle) = scene.vehicles.get(next) else {
                return;
            };
            if vehicle.passenger.is_some() {
                self.sit(next);
                return;
            }
            at = next;
        }
    }

    pub fn update(
        &mut self,
        seconds: f32,
        held: Held,
        scene: &Scene,
        which: Which,
    ) -> Option<Camera> {
        let vehicle = scene.vehicles.get(self.vehicle)?;
        let camera = which(vehicle)?;
        let viewpoints = &camera.viewpoints;
        let viewpoint = |at: usize| viewpoints.get(at).or(viewpoints.last());
        if let Some(glide) = &mut self.glide {
            glide.seconds += seconds;
            if glide.seconds >= GLIDE {
                let to = glide.to;
                self.arrive(to);
            }
        }
        let from = viewpoint(self.at)?;
        // Everything below is fixed to the vehicle as the head sees it.
        let seat = Vec3::from(viewpoints.first()?.offset);
        let mut vehicle = vehicle.clone();
        if self.turned {
            vehicle.place = half_turn(vehicle.place);
            vehicle.step = vehicle.step.map(|step| Step {
                was: half_turn(step.was),
                now: half_turn(step.now),
                ..step
            });
            // The same movement, seen from the axes turned round.
            let round = Mat4::from_diagonal(Vec4::new(-1.0, 1.0, -1.0, 1.0));
            vehicle.body_moved = round * vehicle.body_moved * round;
        }
        let vehicle = &Vehicle {
            place: self
                .head
                .ride_vehicle(&vehicle, seat, &camera.sway, scene.clock),
            ..vehicle
        };
        if let Some(glide) = self.glide {
            let to = viewpoint(glide.to)?;
            return Some(self.on_the_way(vehicle, from, to, glide));
        }
        (self.turn, self.fov) = (from.turn, from.fov);
        self.turn_head(seconds, from);
        self.lens.turn(Held::axis(held.up, held.down) * seconds);
        self.lens.advance(seconds, 1.0);
        Some(mounted(
            vehicle,
            from.offset,
            from.direction,
            self.yaw,
            self.pitch,
            BASE_FOV * self.lens.scale(from.fov),
        ))
    }

    /// The camera part of the way between two viewpoints, starting and stopping gently.
    fn on_the_way(
        &self,
        vehicle: &Vehicle,
        from: &Viewpoint,
        to: &Viewpoint,
        glide: Glide,
    ) -> Camera {
        let share = 0.5 - 0.5 * (glide.seconds / GLIDE * PI).cos();
        let mix = |a: f32, b: f32| a + (b - a) * share;
        let (from_yaw, from_pitch) = blueprint_angles(Vec3::from(from.direction));
        let (to_yaw, to_pitch) = blueprint_angles(Vec3::from(to.direction));
        let zoom = mix(glide.lens, 0.0);
        let lens = Lens {
            wanted: zoom,
            shown: zoom,
        };
        mounted(
            vehicle,
            std::array::from_fn(|axis| mix(from.offset[axis], to.offset[axis])),
            [0.0, 0.0, 1.0],
            mix(from_yaw + self.yaw, to_yaw),
            -mix(from_pitch - self.pitch, to_pitch),
            BASE_FOV * lens.scale([mix(from.fov[0], to.fov[0]), mix(from.fov[1], to.fov[1])]),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camera::test::{scene, vehicle};
    use glam::Mat3;

    fn cab(vehicle: &Vehicle) -> Option<&CabCamera> {
        vehicle.cab.as_ref()
    }

    fn at(x: f32, glides: bool) -> Viewpoint {
        Viewpoint {
            offset: [x, 2.5, 8.0],
            direction: [0.0, 0.0, 1.0],
            turn: [1.75, 0.95],
            fov: [0.4, 1.0],
            glides: [glides; 2],
        }
    }

    fn train_with(viewpoints: Vec<Viewpoint>) -> [Vehicle; 1] {
        let mut car = vehicle(0.0, Mat3::IDENTITY);
        car.cab = Some(CabCamera {
            viewpoints,
            ..CabCamera::default()
        });
        [car]
    }

    fn train() -> [Vehicle; 1] {
        train_with(vec![at(-0.5, false), at(-1.5, true)])
    }

    #[test]
    fn the_head_turns_within_what_the_cab_allows() {
        let train = train();
        let scene = scene(&train);
        let mut seat = Seat::default();
        seat.update(0.0, Held::default(), &scene, cab);
        seat.look(10.0, 10.0);
        let camera = seat.update(0.0, Held::default(), &scene, cab).unwrap();
        assert!((camera.yaw - 1.75).abs() < 1e-5, "{}", camera.yaw);
        assert!((camera.pitch + 0.95).abs() < 1e-5, "{}", camera.pitch);
    }

    #[test]
    fn the_cab_at_the_back_is_the_other_one_turned_round() {
        let mut train = train();
        let mut seat = Seat::default();
        let ahead = seat.update(0.0, Held::default(), &scene(&train), cab);
        seat.look(0.5, 0.0);
        train[0].cab_turned = true;
        seat.change_to(0, true);
        let back = seat.update(0.0, Held::default(), &scene(&train), cab);
        let (ahead, back) = (ahead.unwrap(), back.unwrap());
        assert_eq!(back.position.x, -ahead.position.x);
        assert_eq!(back.position.y, ahead.position.y);
        assert_eq!(back.position.z, -ahead.position.z);
        // Looking its own way again.
        assert!(back.forward().dot(ahead.forward()) < -0.999);
    }

    #[test]
    fn a_raised_seat_moves_the_same_way_in_the_cab_at_the_back() {
        let mut train = train();
        train[0].cab.as_mut().unwrap().sway = world::Sway {
            spring: [0.1; 3],
            damping: [0.01; 3],
        };
        let moved = Vec3::new(0.01, 0.14, 0.05);
        for turned in [false, true] {
            train[0].cab_turned = turned;
            let mut place = |by| {
                train[0].body_moved = Mat4::from_translation(by);
                let mut seat = Seat::default();
                seat.change_to(0, turned);
                let camera = seat.update(0.0, Held::default(), &scene(&train), cab);
                camera.unwrap().position
            };
            let by = (place(moved) - place(Vec3::ZERO)).as_vec3();
            assert!(by.abs_diff_eq(moved, 1e-5), "{turned}: {by}");
        }
    }

    #[test]
    fn left_and_right_go_round_every_viewpoint() {
        let train = train_with(vec![at(0.0, false), at(1.0, true), at(2.0, true)]);
        let scene = scene(&train);
        let mut seat = Seat::default();
        let mut go = |by| {
            seat.change_viewpoint(by, &scene, cab);
            let camera = seat.update(GLIDE, Held::default(), &scene, cab).unwrap();
            camera.position.x
        };
        assert_eq!([go(1), go(1), go(1)], [1.0, 2.0, 0.0]);
        assert_eq!([go(-1), go(-1), go(-1)], [2.0, 1.0, 0.0]);
    }

    #[test]
    fn the_head_glides_and_takes_no_other_key_on_the_way() {
        let mut there = at(1.0, true);
        there.direction = [1.0, 0.0, 0.0];
        let train = train_with(vec![at(0.0, false), there]);
        let scene = scene(&train);
        let mut seat = Seat::default();
        let wait =
            |seat: &mut Seat, seconds| seat.update(seconds, Held::default(), &scene, cab).unwrap();
        wait(&mut seat, 0.0);
        seat.look(0.5, 0.0);
        seat.change_viewpoint(1, &scene, cab);
        let start = wait(&mut seat, 0.0);
        assert!(start.position.x.abs() < 1e-6 && (start.yaw - 0.5).abs() < 1e-5);
        let middle = wait(&mut seat, GLIDE / 2.0);
        assert!((middle.position.x - 0.5).abs() < 1e-5);
        seat.change_viewpoint(1, &scene, cab);
        seat.look(1.0, 0.0);
        let end = wait(&mut seat, GLIDE);
        assert!((end.position.x - 1.0).abs() < 1e-5);
        assert!((end.yaw - PI / 2.0).abs() < 1e-5, "{}", end.yaw);
    }

    #[test]
    fn it_jumps_where_the_file_has_no_glide() {
        let train = train_with(vec![at(0.0, false), at(1.0, false)]);
        let scene = scene(&train);
        let mut seat = Seat::default();
        seat.change_viewpoint(1, &scene, cab);
        let camera = seat.update(0.0, Held::default(), &scene, cab).unwrap();
        assert_eq!(camera.position.x, 1.0);
    }

    #[test]
    fn a_direction_straight_back_still_looks_forwards() {
        // The Class 365's passenger camera: the game gives no yaw to a direction with X = 0.
        let train = train_with(vec![Viewpoint {
            direction: [0.0, 0.0, -1.0],
            ..at(0.0, false)
        }]);
        let camera = Seat::default()
            .update(0.0, Held::default(), &scene(&train), cab)
            .unwrap();
        assert!(camera.yaw.abs() < 1e-6 && camera.pitch.abs() < 1e-6);
    }

    #[test]
    fn a_scenario_turns_the_head_to_a_control_and_back() {
        let train = train_with(vec![at(0.5, false)]);
        let scene = scene(&train);
        let mut seat = Seat::default();
        let wait = |seat: &mut Seat, seconds| {
            let camera = seat.update(seconds, Held::default(), &scene, cab).unwrap();
            (camera.yaw, camera.fov / BASE_FOV)
        };
        wait(&mut seat, 0.0);
        seat.look(0.2, 0.0);
        let (ahead, wide) = wait(&mut seat, 0.0);
        // The control is a metre ahead and a metre to the right of the eyes.
        let eyes = Vec3::from(at(0.5, false).offset);
        seat.look_at(eyes + Vec3::new(1.0, 0.0, 1.0), 2.0, 3.0, 1.0);
        seat.look(1.0, 0.0);
        let (half, _) = wait(&mut seat, 1.0);
        assert!((half - (ahead + PI / 4.0) / 2.0).abs() < 1e-5, "{half}");
        let (there, close) = wait(&mut seat, 1.0);
        assert!((there - PI / 4.0).abs() < 1e-5 && close < wide);
        // It stays for its time, then the player can turn again.
        assert!((wait(&mut seat, 2.9).0 - PI / 4.0).abs() < 1e-5);
        seat.look(-0.5, 0.0);
        assert!((wait(&mut seat, 0.2).0 - PI / 4.0).abs() < 1e-5);
        seat.look_ahead(1.0);
        wait(&mut seat, 1.0);
        let (yaw, fov) = wait(&mut seat, 0.1);
        assert!(yaw.abs() < 1e-5 && (fov - wide).abs() < 1e-5);
    }

    #[test]
    fn up_zooms_in() {
        let train = train();
        let scene = scene(&train);
        let held = Held {
            up: true,
            ..Held::default()
        };
        let camera = Seat::default().update(2.0, held, &scene, cab).unwrap();
        assert!(
            (camera.fov - 0.4 * crate::camera::BASE_FOV).abs() < 1e-5,
            "{}",
            camera.fov
        );
    }
}

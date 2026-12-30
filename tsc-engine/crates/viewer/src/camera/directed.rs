//! What a scenario does with the camera (tsc-spec/specs/scenarios.md, "Named objects and placed
//! cameras"): other views for a while, cameras it has placed itself, and looking at things.

use glam::{DVec3, Vec3};
use render::Camera;

use super::{Rig, View, angles};

/// A place on the path of a camera a scenario has placed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stop {
    pub position: DVec3,
    /// The way it looks.
    pub forward: Vec3,
    /// Radians across, whatever the player's own field of view.
    pub fov: f32,
    /// How long it takes to the next, or stays at the last.
    pub seconds: f32,
}

/// A camera going along its path.
#[derive(Debug, Clone, Default)]
pub(super) struct Path {
    stops: Vec<Stop>,
    at: usize,
    /// Since it left stop `at`.
    seconds: f32,
}

impl Path {
    pub fn new(stops: Vec<Stop>) -> Self {
        Self {
            stops,
            ..Self::default()
        }
    }

    /// Where it is after `seconds`. `None` once it has been everywhere.
    pub fn update(&mut self, seconds: f32) -> Option<Camera> {
        self.seconds += seconds;
        while self.seconds >= self.stops.get(self.at)?.seconds {
            self.seconds -= self.stops[self.at].seconds;
            self.at += 1;
        }
        let from = self.stops[self.at];
        let to = self.stops.get(self.at + 1).copied().unwrap_or(from);
        let share = self.seconds / from.seconds;
        let forward = from.forward.lerp(to.forward, share);
        let (yaw, pitch) = angles(forward.normalize_or(from.forward));
        Some(Camera {
            position: from.position.lerp(to.position, f64::from(share)),
            yaw,
            pitch,
            roll: 0.0,
            fov: from.fov + (to.fov - from.fov) * share,
        })
    }
}

/// What the camera is to look at.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Subject {
    /// A vehicle of the player's train.
    Vehicle(usize),
    Point(DVec3),
}

/// The camera to go back to.
#[derive(Debug, Clone, Copy)]
pub(super) struct Return {
    pub view: View,
    /// Seconds until then; `None` when the path of the placed camera ends.
    pub left: Option<f32>,
    /// For a placed camera to go back to: what it gives way to in turn.
    placed: Option<(View, Option<f32>)>,
}

impl Rig {
    /// Uses `view` for so many seconds, or with 0 until something else is chosen.
    pub fn show(&mut self, view: View, seconds: f32) {
        let from = self.view;
        let placed = self.back.filter(|_| from == View::Placed);
        self.select(view);
        self.back = (seconds > 0.0).then_some(Return {
            view: from,
            left: Some(seconds),
            placed: placed.map(|back| (back.view, back.left)),
        });
    }

    /// Uses a camera that goes along this path, then the one before it again. Above 0, `seconds`
    /// ends it sooner.
    pub fn show_path(&mut self, stops: Vec<Stop>, seconds: f32) {
        if stops.is_empty() {
            return;
        }
        let from = match (self.view, self.back) {
            // One placed camera after another goes back to where the first came from.
            (View::Placed, Some(back)) => back.view,
            (View::Placed, None) => View::Front,
            (view, _) => view,
        };
        self.queue.clear();
        self.path = Path::new(stops);
        self.view = View::Placed;
        self.back = Some(Return {
            view: from,
            left: (seconds > 0.0).then_some(seconds),
            placed: None,
        });
    }

    /// Counts down to the camera before.
    pub(super) fn go_back(&mut self, seconds: f32) {
        let Some(Return {
            view,
            left: Some(left),
            placed,
        }) = &mut self.back
        else {
            return;
        };
        *left -= seconds;
        if *left <= 0.0 {
            let (view, placed) = (*view, *placed);
            if view == View::Placed {
                // ASSUMPTION(Q132): a placed camera goes on where it was left.
                self.view = view;
                self.back = placed.map(|(view, left)| Return {
                    view,
                    left,
                    placed: None,
                });
            } else {
                self.select(view);
            }
        }
    }

    /// Turns the free camera to something, or has the outside camera go round it. The others
    /// take no notice, as in the game. `at` is where the subject is now.
    pub fn look_at(&mut self, subject: Subject, at: DVec3) {
        // A view asked for just before is the one meant.
        let view = self.queue.iter().rev().find_map(|input| match input {
            super::Input::Select(view) => Some(*view),
            _ => None,
        });
        match view.unwrap_or(self.view) {
            View::Free => self.turn_to = Some(at),
            View::Front | View::Rear => self.external.follow(subject),
            _ => {}
        }
    }

    /// Puts the free camera somewhere, looking the way it did. False if it is not in use.
    pub fn jump_to(&mut self, position: DVec3) -> bool {
        let coming = |input: &super::Input| matches!(input, super::Input::Select(View::Free));
        if self.view != View::Free && !self.queue.iter().any(coming) {
            return false;
        }
        self.jump = Some(position);
        true
    }

    /// Turns the driver's head to a point of the vehicle, metres in its axes, in `seconds`, and
    /// keeps it there for `stay`. `zoom` is the lens's, 0 all the way out and 1 all the way in.
    pub fn look_at_control(&mut self, point: Vec3, seconds: f32, stay: f32, zoom: f32) {
        self.show(View::Cab, 0.0);
        self.cab.look_at(point, seconds, stay, zoom);
    }

    /// Turns the driver's head back ahead in `seconds`.
    pub fn look_ahead(&mut self, seconds: f32) {
        self.cab.look_ahead(seconds);
    }
}

#[cfg(test)]
mod tests {
    use glam::Mat3;

    use super::*;
    use crate::camera::test::{scene, start, vehicle};
    use crate::camera::{BASE_FOV, Held};

    fn stop(x: f64, forward: Vec3, fov: f32, seconds: f32) -> Stop {
        Stop {
            position: DVec3::new(x, 0.0, 0.0),
            forward,
            fov,
            seconds,
        }
    }

    #[test]
    fn a_path_goes_straight_from_place_to_place() {
        let mut path = Path::new(vec![
            stop(0.0, Vec3::Z, 1.0, 2.0),
            stop(10.0, Vec3::X, 0.5, 0.0),
            stop(20.0, Vec3::X, 0.5, 4.0),
        ]);
        let camera = path.update(1.0).unwrap();
        assert_eq!((camera.position.x, camera.fov), (5.0, 0.75));
        assert!((camera.yaw - std::f32::consts::FRAC_PI_4).abs() < 1e-6);
        // A place with no time is gone through; the last one holds the camera for its own.
        assert_eq!(path.update(1.0).unwrap().position.x, 20.0);
        assert_eq!(path.update(3.9).unwrap().position.x, 20.0);
        assert!(path.update(0.2).is_none());
        assert!(Path::new(Vec::new()).update(1.0).is_none());
    }

    #[test]
    fn a_placed_camera_gives_the_view_back() {
        let train = [vehicle(0.0, Mat3::IDENTITY)];
        let mut rig = start();
        let run =
            |rig: &mut Rig, seconds| rig.update(seconds, Held::default(), Some(&scene(&train)));
        rig.select(View::Rear);
        run(&mut rig, 0.0);
        rig.show_path(vec![stop(50.0, Vec3::Z, 0.4, 2.0)], 0.0);
        let camera = run(&mut rig, 1.0);
        assert_eq!((camera.position.x, rig.view()), (50.0, View::Placed));
        assert!((camera.fov - 0.4).abs() < 1e-6);
        let camera = run(&mut rig, 1.5);
        assert_eq!(rig.view(), View::Rear);
        assert!((camera.fov - BASE_FOV).abs() < 1e-5);
        // A shorter time of the script's ends it sooner.
        rig.show_path(vec![stop(50.0, Vec3::Z, 0.4, 20.0)], 1.0);
        run(&mut rig, 0.5);
        assert_eq!(rig.view(), View::Placed);
        run(&mut rig, 0.6);
        assert_eq!(rig.view(), View::Rear);
    }

    #[test]
    fn a_view_shown_for_a_while_goes_back_unless_the_player_picks_another() {
        let train = [vehicle(0.0, Mat3::IDENTITY)];
        let mut rig = start();
        let run = |rig: &mut Rig, seconds| {
            rig.update(seconds, Held::default(), Some(&scene(&train)));
            rig.view()
        };
        rig.show(View::Yard, 2.0);
        assert_eq!(run(&mut rig, 1.0), View::Yard);
        assert_eq!(run(&mut rig, 1.5), View::Free);
        rig.show(View::Yard, 2.0);
        run(&mut rig, 1.0);
        rig.select(View::Coupling);
        assert_eq!(run(&mut rig, 5.0), View::Coupling);
        assert_eq!(run(&mut rig, 5.0), View::Coupling);
        rig.show(View::Yard, 0.0);
        assert_eq!(run(&mut rig, 500.0), View::Yard);
    }

    #[test]
    fn a_placed_camera_comes_back_after_a_view_shown_for_a_while() {
        let train = [vehicle(0.0, Mat3::IDENTITY)];
        let mut rig = start();
        let run = |rig: &mut Rig, seconds| {
            rig.update(seconds, Held::default(), Some(&scene(&train)));
            rig.view()
        };
        rig.select(View::Rear);
        run(&mut rig, 0.0);
        rig.show_path(vec![stop(50.0, Vec3::Z, 0.4, 4.0)], 0.0);
        run(&mut rig, 1.0);
        rig.show(View::Yard, 2.0);
        assert_eq!(run(&mut rig, 1.0), View::Yard);
        assert_eq!(run(&mut rig, 1.5), View::Placed);
        // It still gives way to what was there before it.
        assert_eq!(run(&mut rig, 5.0), View::Rear);
    }

    #[test]
    fn the_free_camera_jumps_and_turns() {
        let mut rig = start();
        assert!(rig.jump_to(DVec3::new(100.0, 10.0, 100.0)));
        rig.look_at(Subject::Point(DVec3::ZERO), DVec3::new(110.0, 10.0, 100.0));
        let camera = rig.update(0.0, Held::default(), None);
        assert_eq!(camera.position, DVec3::new(100.0, 10.0, 100.0));
        assert!((camera.forward() - Vec3::X).length() < 1e-5);
        // Only when it is in use, or is about to be.
        let train = [vehicle(0.0, Mat3::IDENTITY)];
        rig.select(View::Front);
        rig.update(0.0, Held::default(), Some(&scene(&train)));
        assert!(!rig.jump_to(DVec3::ZERO));
        rig.show(View::Free, 1.5);
        assert!(rig.jump_to(DVec3::ZERO));
    }

    #[test]
    fn the_outside_camera_goes_round_what_it_is_shown() {
        let train = [vehicle(0.0, Mat3::IDENTITY), vehicle(-20.0, Mat3::IDENTITY)];
        let mut rig = start();
        rig.select(View::Front);
        let look = |rig: &mut Rig| {
            let camera = rig.update(9.0, Held::default(), Some(&scene(&train)));
            camera.position + camera.forward().as_dvec3() * 15.0
        };
        look(&mut rig);
        let place = DVec3::new(300.0, 4.0, 300.0);
        rig.look_at(Subject::Point(place), place);
        look(&mut rig);
        assert!(look(&mut rig).distance(place) < 0.01);
        rig.look_at(Subject::Vehicle(1), DVec3::ZERO);
        look(&mut rig);
        assert!(look(&mut rig).distance(DVec3::new(0.0, 2.0, -20.0)) < 0.01);
    }
}

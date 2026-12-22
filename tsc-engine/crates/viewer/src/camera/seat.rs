//! The cab and passenger cameras: a head turning at a viewpoint inside a vehicle.

use std::f32::consts::{PI, TAU};

use render::Camera;
use world::CabCamera;

use super::{BASE_FOV, Held, Lens, Scene, Vehicle, mounted};

/// The most a seated head pitches, radians.
const PITCH_MOST: f32 = 1.47;

type Which = fn(&Vehicle) -> Option<CabCamera>;

#[derive(Debug, Clone, Default)]
pub struct Seat {
    pub vehicle: usize,
    /// At the window rather than in the seat.
    window: bool,
    /// Radians from the viewpoint's direction, right and down.
    yaw: f32,
    pitch: f32,
    pub lens: Lens,
    /// The limits and field of view range of the viewpoint shown last, for the mouse.
    turn: [f32; 2],
    fov: [f32; 2],
}

impl Seat {
    /// Sits down in `vehicle`, looking straight ahead.
    pub fn sit(&mut self, vehicle: usize) {
        *self = Self {
            vehicle,
            turn: self.turn,
            fov: self.fov,
            ..Self::default()
        };
    }

    pub fn look(&mut self, x: f32, y: f32) {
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

    /// Goes to the next viewpoint of the ring: the seat and, if there is one, the window.
    // Extra viewpoints are not read from the blueprint yet.
    pub fn change_viewpoint(&mut self, scene: &Scene, which: Which) {
        let has_window = scene
            .vehicles
            .get(self.vehicle)
            .and_then(which)
            .is_some_and(|camera| camera.window.is_some());
        if has_window {
            self.window = !self.window;
            (self.yaw, self.pitch) = (0.0, 0.0);
            self.lens = Lens::default();
        }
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
        let (offset, direction, fov) = match camera.window.filter(|_| self.window) {
            Some(window) => (window.offset, window.direction, window.fov),
            None => (camera.offset, camera.direction, camera.fov),
        };
        (self.turn, self.fov) = (camera.turn, fov);
        self.lens.turn(Held::axis(held.up, held.down) * seconds);
        self.lens.advance(seconds, 1.0);
        Some(mounted(
            vehicle,
            offset,
            direction,
            self.yaw,
            self.pitch,
            BASE_FOV * self.lens.scale(fov),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camera::test::{scene, vehicle};
    use glam::Mat3;
    use world::Viewpoint;

    fn cab(vehicle: &Vehicle) -> Option<CabCamera> {
        vehicle.cab
    }

    fn train() -> [Vehicle; 1] {
        let mut car = vehicle(0.0, Mat3::IDENTITY);
        car.cab = Some(CabCamera {
            offset: [-0.5, 2.5, 8.0],
            direction: [0.0, 0.0, 1.0],
            turn: [1.75, 0.95],
            fov: [0.4, 1.0],
            window: Some(Viewpoint {
                offset: [-1.5, 2.5, 8.0],
                direction: [0.0, 0.0, 1.0],
                fov: [0.4, 1.0],
            }),
        });
        [car]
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
    fn left_and_right_go_to_the_window_and_back() {
        let train = train();
        let scene = scene(&train);
        let mut seat = Seat::default();
        let x = |seat: &mut Seat| {
            seat.change_viewpoint(&scene, cab);
            let camera = seat.update(0.0, Held::default(), &scene, cab).unwrap();
            camera.position.x
        };
        assert_eq!(x(&mut seat), -1.5);
        assert_eq!(x(&mut seat), -0.5);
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

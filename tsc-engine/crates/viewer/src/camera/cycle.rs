//! `CycleCamera` (tsc-spec/specs/camera-input.md, "Selecting a camera"): the next camera of the
//! game's ring.

use super::{Rig, Scene, View};

impl Rig {
    /// Asks for the next camera of the ring.
    // The game has this on a button of the gamepad only.
    pub fn cycle(&mut self) {
        self.queue.push(super::Input::Cycle);
    }

    /// External, cab, head out on the left, then on the right, free, passenger, coupling. From
    /// the other cameras it goes nowhere, and a placed one counts as the view before it.
    pub(super) fn next_camera(&mut self, scene: Option<&Scene>) {
        if scene.is_none() {
            return;
        }
        match self.kind() {
            View::Front => {
                if !self.goes_to(View::Cab, scene) {
                    self.lean_out(scene);
                }
            }
            View::Cab => self.lean_out(scene),
            View::HeadOut if self.view == View::Placed => {}
            View::HeadOut if self.head_out.is_left() => self.head_out.go_to(false),
            View::HeadOut => {
                self.goes_to(View::Free, scene);
            }
            View::Free => {
                if !self.goes_to(View::Passenger, scene) {
                    self.goes_to(View::Coupling, scene);
                }
            }
            View::Passenger => {
                self.goes_to(View::Coupling, scene);
            }
            View::Coupling => {
                self.goes_to(View::Front, scene);
            }
            View::Rear | View::Trackside | View::Yard | View::Placed => {}
        }
    }

    /// The head out camera, out of this side.
    pub(super) fn lean(&mut self, left: bool, scene: Option<&Scene>) {
        if self.goes_to(View::HeadOut, scene) {
            self.head_out.go_to(left);
        }
    }

    /// Without a head out camera the ring ends here, as in the game.
    fn lean_out(&mut self, scene: Option<&Scene>) {
        if self.goes_to(View::HeadOut, scene) {
            self.head_out.go_to(true);
        }
    }

    /// Whether the train has this camera, which is then used. That also ends a view shown for a
    /// while.
    fn goes_to(&mut self, view: View, scene: Option<&Scene>) -> bool {
        self.switch(view, scene);
        let there = self.view == view;
        if there {
            self.back = None;
        }
        there
    }
}

#[cfg(test)]
mod tests {
    use glam::Mat3;
    use world::{CabCamera, HeadOutCamera, Viewpoint};

    use super::*;
    use crate::camera::test::{scene, start, vehicle};
    use crate::camera::{Held, Vehicle};

    fn step(rig: &mut Rig, scene: &Scene) -> (View, f64) {
        rig.cycle();
        let camera = rig.update(10.0, Held::default(), Some(scene));
        (rig.view(), camera.position.x)
    }

    fn with_everything(primary_left: bool) -> Vehicle {
        let seat = CabCamera {
            viewpoints: vec![Viewpoint::default()],
            ..CabCamera::default()
        };
        let mut car = vehicle(0.0, Mat3::IDENTITY);
        car.cab = Some(seat.clone());
        car.passenger = Some(seat);
        car.head_out = Some(HeadOutCamera {
            primary_left,
            left: [-1.5, 2.6, 8.0],
            right: [1.5, 2.6, 8.0],
        });
        car
    }

    #[test]
    fn it_goes_round_the_ring_with_the_left_side_first() {
        for primary_left in [true, false] {
            let train = [with_everything(primary_left)];
            let scene = scene(&train);
            let mut rig = start();
            rig.select(View::Front);
            rig.update(0.0, Held::default(), Some(&scene));
            assert_eq!(step(&mut rig, &scene).0, View::Cab);
            assert_eq!(step(&mut rig, &scene), (View::HeadOut, -1.5));
            assert_eq!(step(&mut rig, &scene), (View::HeadOut, 1.5));
            for view in [View::Free, View::Passenger, View::Coupling, View::Front] {
                assert_eq!(step(&mut rig, &scene).0, view);
            }
        }
    }

    #[test]
    fn the_head_goes_out_of_the_side_asked_for() {
        let train = [with_everything(true)];
        let scene = scene(&train);
        let mut rig = start();
        for (left, x) in [(false, 1.5), (true, -1.5), (true, -1.5)] {
            rig.lean_to(left);
            let camera = rig.update(0.1, Held::default(), Some(&scene));
            assert_eq!((rig.view(), camera.position.x), (View::HeadOut, x));
            assert_eq!(rig.look_of().left, left);
        }
    }

    #[test]
    fn it_ends_where_there_is_no_head_out_camera() {
        let mut car = with_everything(true);
        car.head_out = None;
        car.passenger = None;
        let train = [car];
        let scene = scene(&train);
        let mut rig = start();
        for view in [View::Coupling, View::Front, View::Cab, View::Cab] {
            assert_eq!(step(&mut rig, &scene).0, view);
        }
    }

    #[test]
    fn it_goes_nowhere_from_a_camera_outside_the_ring() {
        let train = [with_everything(true)];
        let scene = scene(&train);
        for view in [View::Rear, View::Trackside, View::Yard] {
            let mut rig = start();
            rig.show(view, 25.0);
            rig.update(0.0, Held::default(), Some(&scene));
            assert_eq!(step(&mut rig, &scene).0, view);
            assert_eq!(step(&mut rig, &scene).0, view);
            // Its time runs on.
            assert_eq!(step(&mut rig, &scene).0, View::Free);
        }
    }

    #[test]
    fn it_needs_a_train() {
        let mut rig = start();
        rig.cycle();
        rig.update(0.0, Held::default(), None);
        assert_eq!(rig.view(), View::Free);
    }
}

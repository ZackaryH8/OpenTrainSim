//! `CycleCamera` (tsc-spec/specs/camera-input.md, "Selecting a camera"): the next camera of the
//! game's ring that the train has something for.

use super::{Rig, Scene, View};

/// The ring. The head out camera shows its other side before the ring goes on.
const RING: [View; 6] = [
    View::Front,
    View::Cab,
    View::HeadOut,
    View::Free,
    View::Passenger,
    View::Coupling,
];

impl Rig {
    /// Asks for the next camera of the ring.
    // The game has this on a joystick button only.
    #[cfg_attr(not(test), expect(dead_code, reason = "no joystick input yet"))]
    pub fn cycle(&mut self) {
        self.back = None;
        self.queue.push(super::Input::Cycle);
    }

    pub(super) fn next_camera(&mut self, scene: Option<&Scene>) {
        let Some(scene) = scene else { return };
        let driver = scene.vehicles.get(scene.driver);
        if self.view == View::HeadOut
            && let Some(camera) = driver.and_then(|vehicle| vehicle.head_out)
            && self.head_out.other_side(&camera)
        {
            return;
        }
        let at = match self.view {
            View::Rear => View::Front,
            view => view,
        };
        // ASSUMPTION(Q131): from a camera outside the ring, it starts at the external one.
        let first = RING.iter().position(|&view| view == at);
        let first = first.map_or(0, |at| at + 1);
        let next = RING
            .iter()
            .cycle()
            .skip(first)
            .take(RING.len())
            .find(|view| {
                // Asked here, as choosing a cab that is not there is reported to the player.
                match view {
                    View::Cab => driver.is_some_and(|vehicle| vehicle.cab.is_some()),
                    View::HeadOut => driver.is_some_and(|vehicle| vehicle.head_out.is_some()),
                    View::Passenger => scene.vehicles.iter().any(|v| v.passenger.is_some()),
                    _ => true,
                }
            });
        if let Some(&view) = next {
            self.switch(view, Some(scene));
        }
    }
}

#[cfg(test)]
mod tests {
    use glam::Mat3;
    use world::{CabCamera, HeadOutCamera, Viewpoint};

    use super::*;
    use crate::camera::Held;
    use crate::camera::test::{scene, start, vehicle};

    fn step(rig: &mut Rig, scene: &Scene) -> (View, f64) {
        rig.cycle();
        let camera = rig.update(10.0, Held::default(), Some(scene));
        (rig.view(), camera.position.x)
    }

    #[test]
    fn it_goes_round_the_ring_with_both_sides_of_the_head_out_camera() {
        let seat = CabCamera {
            viewpoints: vec![Viewpoint::default()],
            ..CabCamera::default()
        };
        for primary_left in [true, false] {
            let mut car = vehicle(0.0, Mat3::IDENTITY);
            car.cab = Some(seat.clone());
            car.passenger = Some(seat.clone());
            car.head_out = Some(HeadOutCamera {
                primary_left,
                left: [-1.5, 2.6, 8.0],
                right: [1.5, 2.6, 8.0],
            });
            let train = [car];
            let scene = scene(&train);
            let mut rig = start();
            rig.select(View::Rear);
            rig.update(0.0, Held::default(), Some(&scene));
            assert_eq!(step(&mut rig, &scene).0, View::Cab);
            let first = if primary_left { -1.5 } else { 1.5 };
            assert_eq!(step(&mut rig, &scene), (View::HeadOut, first));
            assert_eq!(step(&mut rig, &scene), (View::HeadOut, -first));
            for view in [View::Free, View::Passenger, View::Coupling, View::Front] {
                assert_eq!(step(&mut rig, &scene).0, view);
            }
        }
    }

    #[test]
    fn what_the_train_lacks_is_passed_over_in_silence() {
        let train = [vehicle(0.0, Mat3::IDENTITY)];
        let scene = scene(&train);
        let mut rig = start();
        for view in [View::Coupling, View::Front, View::Free, View::Coupling] {
            assert_eq!(step(&mut rig, &scene).0, view);
        }
        assert!(!rig.take_no_cab());
        // A camera outside the ring goes to the external one.
        rig.select(View::Yard);
        rig.update(0.0, Held::default(), Some(&scene));
        assert_eq!(step(&mut rig, &scene).0, View::Front);
    }

    #[test]
    fn it_ends_a_view_shown_for_a_while_and_needs_a_train() {
        let train = [vehicle(0.0, Mat3::IDENTITY)];
        let scene = scene(&train);
        let mut rig = start();
        rig.show(View::Yard, 2.0);
        rig.update(0.0, Held::default(), Some(&scene));
        assert_eq!(step(&mut rig, &scene).0, View::Front);
        assert_eq!(step(&mut rig, &scene).0, View::Free);
        rig.cycle();
        rig.update(0.0, Held::default(), None);
        assert_eq!(rig.view(), View::Free);
    }
}

//! How rough the ride feels: a standing passenger who sways as the vehicle speeds up, brakes and
//! goes round curves (spec: `scenarios.md`, "Ride comfort").
//!
//! The game stands a light upright body on the vehicle, held at its foot by a spring, and takes how
//! far it leans for how hard the vehicle pushes. [`Passenger`] is that body, for leans small enough
//! that sideways and lengthways do not affect each other.

use saves::Archive;

/// The body: tonnes, and metres from its foot to its middle.
const MASS: f32 = 0.07;
const HEIGHT: f32 = 1.0;
/// About its foot: a capsule 2 m between the middles of its ends, 0.1 m in radius.
const INERTIA: f32 = 0.098;
/// The spring that rights it, and what damps it.
const SPRING: f32 = 2.0;
const DAMPING: f32 = 0.3;
/// The joint goes no further, radians.
const FURTHEST: f32 = std::f32::consts::FRAC_PI_4;
/// A lean, as its sine, up to this feels like nothing.
const UNFELT: f32 = 0.05;
/// How the rest becomes the sine of what is felt.
const FELT: f32 = 1.6;
const GRAVITY: f32 = 9.81;
/// The longest step, seconds.
const STEP: f32 = 1.0 / 60.0;

/// Someone standing in a vehicle.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Passenger {
    /// To the side and along the vehicle, radians.
    lean: [f32; 2],
    /// Radians per second.
    rate: [f32; 2],
}

impl Passenger {
    /// Saves how they lean, or puts it back.
    pub fn keep(&mut self, archive: &mut Archive) {
        archive.value("lean", &mut self.lean);
        archive.value("rate", &mut self.rate);
    }

    /// `seconds` go by while the floor pushes sideways and along the vehicle this hard, m/s².
    pub fn advance(&mut self, seconds: f32, push: [f32; 2]) {
        let steps = (seconds / STEP).ceil().max(1.0);
        let dt = seconds / steps;
        for _ in 0..steps as u32 {
            for ((lean, rate), push) in self.lean.iter_mut().zip(&mut self.rate).zip(push) {
                let tips = MASS * HEIGHT * (GRAVITY * lean.sin() + push * lean.cos());
                let rights = SPRING * *lean + DAMPING * *rate;
                *rate += (tips - rights) / INERTIA * dt;
                *lean += *rate * dt;
                if lean.abs() > FURTHEST {
                    *lean = lean.clamp(-FURTHEST, FURTHEST);
                    *rate = 0.0;
                }
            }
        }
    }

    /// How hard the ride feels sideways and along the vehicle, g.
    pub fn felt(&self) -> [f32; 2] {
        self.lean.map(|lean| {
            let lean = lean.sin();
            let felt = (lean.abs() - UNFELT).max(0.0) * FELT;
            felt.min(1.0).asin().copysign(lean)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn after(seconds: f32, push: [f32; 2]) -> [f32; 2] {
        let mut passenger = Passenger::default();
        for _ in 0..(seconds * 30.0) as u32 {
            passenger.advance(1.0 / 30.0, push);
        }
        passenger.felt()
    }

    #[test]
    fn a_gentle_ride_is_not_felt() {
        assert_eq!(after(10.0, [0.0, 0.0]), [0.0, 0.0]);
        assert_eq!(after(10.0, [0.5, -0.8]), [0.0, 0.0]);
    }

    #[test]
    fn hard_braking_is_felt_along_the_vehicle_only() {
        let [side, along] = after(20.0, [0.0, 2.5]);
        assert_eq!(side, 0.0);
        // It settles at the lean where the spring holds it.
        assert!((0.12..0.16).contains(&along), "{along}");
        assert!((after(20.0, [0.0, -2.5])[1] + along).abs() < 1e-3);
    }

    #[test]
    fn a_jerk_feels_worse_than_what_it_settles_to() {
        let mut passenger = Passenger::default();
        let mut worst: f32 = 0.0;
        for _ in 0..90 {
            passenger.advance(1.0 / 30.0, [2.5, 0.0]);
            worst = worst.max(passenger.felt()[0]);
        }
        assert!(worst > after(20.0, [2.5, 0.0])[0] * 1.2, "{worst}");
    }

    #[test]
    fn the_length_of_a_frame_matters_little() {
        let mut slow = Passenger::default();
        for _ in 0..20 {
            slow.advance(0.1, [2.0, 0.0]);
        }
        let quick = after(2.0, [2.0, 0.0]);
        assert!((slow.felt()[0] - quick[0]).abs() < 5e-3);
    }

    #[test]
    fn it_never_falls_over() {
        let felt = after(60.0, [1000.0, 0.0])[0];
        assert!(felt.is_finite() && felt <= std::f32::consts::FRAC_PI_2);
    }
}

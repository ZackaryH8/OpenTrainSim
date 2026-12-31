//! How each car's body rides on its bogies (spec: consist, "Suspension"): its roll, moved on by
//! the physics' steps, and where it is drawn between two of them.

use physics::STEP;
use physics::sway::{Roll, Support};

use super::*;
use crate::camera::Step;
use crate::place::blend;

/// Seconds without a move beyond which the motion is forgotten.
const GAP: f64 = 0.25;
/// Metres a second, and metres, beyond which a car has been put somewhere else.
const FASTEST: f64 = 150.0;
const LEEWAY: f64 = 5.0;

/// Where a car's bogies hold it, before its body rolls.
#[derive(Debug, Clone, Copy)]
pub(in crate::route) struct Held {
    pub place: Placement,
    /// The roll of the front and the rear bogie.
    pub supports: [f32; 2],
}

/// What was seen when the body was last moved on.
#[derive(Debug, Clone, Copy)]
struct Sample {
    point: DVec3,
    velocity: Option<DVec3>,
    supports: [f32; 2],
    /// Seconds the velocity was taken over.
    over: f64,
}

/// A car's body in motion.
#[derive(Debug, Clone, Default)]
pub(in crate::route) struct Ride {
    /// `None` until the car has been seen: it starts upright on its front bogie.
    roll: Option<Roll>,
    sample: Option<Sample>,
    /// Seconds since the sample, and those of them not yet stepped.
    elapsed: f64,
    owed: f64,
    /// The last two places the body was stepped to, and the seconds between them.
    steps: Option<(Placement, Placement, f64)>,
}

impl Ride {
    /// The car as its bogies and the body's roll have it now.
    pub fn place(&self, held: &Held, gear: &RunningGear) -> Placement {
        let Some((_, pivot_height)) = gear.body else {
            return held.place;
        };
        let angle = self.roll.map_or(held.supports[0], |roll| roll.angle);
        let axes = held.place.axes;
        let turn = Mat3::from_axis_angle(axes.z_axis, angle - held.supports[0]);
        let arm = axes.y_axis * pivot_height;
        Placement {
            position: held.place.position + (arm - turn * arm).as_dvec3(),
            axes: turn * axes,
            palettes: [0; 2],
        }
    }

    /// Moves the body on by `seconds` of the car's motion.
    fn advance(&mut self, held: &Held, gear: &RunningGear, seconds: f64) {
        let Some((body, pivot_height)) = gear.body else {
            return;
        };
        if seconds <= 0.0 {
            return;
        }
        self.elapsed += seconds;
        self.owed += seconds;
        let steps = (self.owed / STEP + 1e-6).floor();
        if steps < 1.0 {
            return;
        }
        self.owed = (self.owed - steps * STEP).max(0.0);
        let over = std::mem::take(&mut self.elapsed);

        let axes = held.place.axes;
        // Under the body's weight, along the line it rolls about.
        let point = held.place.position
            + (axes.y_axis * pivot_height + axes.z_axis * gear.ahead).as_dvec3();
        let moved = |from: &Sample| from.point.distance(point);
        let last = self
            .sample
            .filter(|from| over <= GAP && moved(from) <= LEEWAY + FASTEST * over);
        if last.is_none() {
            self.steps = None;
            if self.sample.is_some() {
                self.roll = None;
            }
        }
        let velocity = last.map(|from| (point - from.point) / over);
        let right = DVec3::new(f64::from(axes.z_axis.z), 0.0, f64::from(-axes.z_axis.x))
            .normalize_or_zero();
        let sideways = last
            .and_then(|from| Some((velocity? - from.velocity?) / ((over + from.over) / 2.0)))
            .map_or(0.0, |change| change.dot(right) as f32);
        // The bogies roll evenly from where they were to where they are now, over the steps taken:
        // those are more or less than the time passed when a frame is not a whole number of them.
        let was = last.map_or(held.supports, |from| from.supports);
        let mut supports: [_; 2] = std::array::from_fn(|at| Support {
            roll: was[at],
            rate: (held.supports[at] - was[at]) / (steps * STEP) as f32,
        });
        let roll = self.roll.get_or_insert(Roll {
            angle: held.supports[0],
            rate: 0.0,
        });
        for _ in 0..(steps as u32).min((GAP / STEP) as u32) {
            roll.step(&body, supports, sideways);
            for support in &mut supports {
                support.roll += support.rate * STEP as f32;
            }
        }
        self.sample = Some(Sample {
            point,
            velocity,
            supports: held.supports,
            over,
        });
        let now = self.place(held, gear);
        let was = self.steps.map_or(now, |(_, last, _)| last);
        self.steps = Some((was, now, over));
    }

    /// The two steps to draw between, `share` of a physics step having passed since the last.
    fn between(&self, share: f64) -> Option<Step> {
        let (was, now, over) = self.steps?;
        let share = 1.0 - (1.0 - share) * STEP / over;
        Some(Step {
            was,
            now,
            share: share.clamp(0.0, 1.0) as f32,
        })
    }
}

impl TrainCar {
    /// Where the car is drawn: between two of the physics' steps, if those move it. The camera
    /// inside goes by the same place, so nothing may draw the car at the last step instead.
    pub(super) fn drawn(&self, held: &Held) -> Placement {
        match self.between {
            Some(step) => blend(&step.was, &step.now, step.share),
            None => self.ride.place(held, &self.gear),
        }
    }
}

impl Stock {
    /// Moves the bodies on by `seconds`. `share` is given for a train the physics moves: the
    /// share of its next step that has passed, which its cars are drawn ahead by.
    pub(in crate::route) fn ride(&mut self, seconds: f64, share: Option<f64>) {
        for car in &mut self.cars {
            let Some(held) = car.held else { continue };
            car.ride.advance(&held, &car.gear, seconds);
            car.between = share.and_then(|share| car.ride.between(share));
            car.place = Some(car.drawn(&held));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How the front bogie runs up a cant of 0.08 rad in a second, the rear one following later,
    /// seen by a body at `frames` a second: its roll at the end, and how far it was at most from
    /// midway between the two once both held it.
    fn run_up(frames: u32) -> (f32, f32) {
        let gear = RunningGear {
            body: Some((
                physics::sway::Body::new(48.0, [2.5, 2.0], 2.0, 0.4375, [8e9, 6e7]),
                0.0,
            )),
            ..RunningGear::default()
        };
        let mut ride = Ride::default();
        let mut most = 0.0_f32;
        for frame in 0..=frames {
            let share = frame as f32 / frames as f32;
            let supports = [0.08 * share, 0.0];
            let held = Held {
                place: Placement {
                    position: DVec3::ZERO,
                    axes: Mat3::from_rotation_z(supports[0]),
                    palettes: [0; 2],
                },
                supports,
            };
            let stepped = ride.owed + 1.0 / f64::from(frames) >= STEP;
            ride.advance(&held, &gear, 1.0 / f64::from(frames));
            if share > 0.5 && stepped {
                let roll = ride.roll.map_or(0.0, |roll| roll.angle);
                most = most.max((roll - supports[0] / 2.0).abs());
            }
        }
        (ride.roll.map_or(0.0, |roll| roll.angle), most)
    }

    #[test]
    fn a_body_rolls_alike_at_any_frame_rate() {
        for frames in [12, 20, 30, 37, 50, 60, 75, 90, 144] {
            let (roll, most) = run_up(frames);
            assert!((roll - 0.04).abs() < 2e-3, "{roll} at {frames} a second");
            assert!(most < 1e-4, "{most} from midway at {frames} a second");
        }
    }
}

//! The dynamic (rheostatic or regenerative) brake: the traction motors used as generators.
//!
//! Spec: `tsc-spec/specs/brakes.md`, "Dynamic brake" (`cEngineSimDynamicBrake`, IDA 0x180bfaf30).

use saves::Archive;

use crate::Curve;

/// mph per m/s, the factor the game uses here.
const MPH: f32 = 2.236_936_3;

/// One vehicle's dynamic brake (`cDynamicBrakeBlueprint`).
#[derive(Debug, Clone, PartialEq)]
pub struct DynamicBrake {
    /// `DelayBeforeEngaging`, seconds.
    pub delay: f32,
    /// `MaxForce`, kN.
    pub max_force: f32,
    /// `BrakeEffortVsSpeed`: share of the force against mph.
    pub effort_by_speed: Curve,
    /// How long the control has been on, seconds.
    held: f32,
}

impl DynamicBrake {
    pub fn new(delay: f32, max_force: f32, effort_by_speed: Curve) -> Self {
        Self {
            delay,
            max_force,
            effort_by_speed,
            held: 0.0,
        }
    }

    pub(crate) fn keep(&mut self, archive: &mut Archive) {
        archive.value("held", &mut self.held);
    }

    /// The braking force after `dt` seconds at `speed` m/s with the `DynamicBrake` control at
    /// `control`, kN.
    pub fn step(&mut self, dt: f32, speed: f32, control: f32) -> f32 {
        if control < 1e-5 {
            self.held = 0.0;
            return 0.0;
        }
        self.held += dt;
        if self.held <= self.delay {
            return 0.0;
        }
        self.max_force * self.effort_by_speed.at(MPH * speed.abs()) * control
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The BR155's curve.
    fn brake() -> DynamicBrake {
        DynamicBrake::new(
            1.0,
            360.0,
            Curve::new(vec![
                [2.0, 0.0],
                [3.5, 1.0],
                [35.0, 1.0],
                [75.0, 0.5],
                [90.0, 0.0],
            ]),
        )
    }

    #[test]
    fn it_engages_after_the_delay_and_follows_the_curve_and_the_lever() {
        let mut b = brake();
        assert_eq!(b.step(1.0, 10.0, 0.5), 0.0);
        assert_eq!(b.step(0.5, 10.0, 0.5), 180.0);
        assert_eq!(b.step(0.5, 0.0, 0.5), 0.0);
    }

    #[test]
    fn letting_go_restarts_the_delay() {
        let mut b = brake();
        b.step(2.0, 10.0, 1.0);
        b.step(0.1, 10.0, 0.0);
        assert_eq!(b.step(0.5, 10.0, 1.0), 0.0);
    }
}

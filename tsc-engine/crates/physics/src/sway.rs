//! A vehicle body rolling on its bogies (spec: consist, "Suspension").
//!
//! The body turns about a line through the two places it rests on, which is about rail height,
//! with its weight well above. It is free to roll a little way against each bogie and is stopped
//! there by a very stiff damped spring, so it leans to one side or the other and tips across
//! when the sideways pull changes. Angles are about the vehicle's forward, positive leaning left.

use crate::STEP;

/// Radians the body rolls against a bogie before the spring holds it.
pub const PLAY: f32 = 0.0035;
/// m/s².
const GRAVITY: f32 = 9.81;
/// The share of its spin the body loses a second.
const DAMPING: f32 = 0.05;
/// The torque that resists rolling against each bogie, kN·m.
const FRICTION: f32 = 0.05;
/// Passes over the limits in a step.
const PASSES: usize = 7;

/// What of a vehicle decides how it rolls.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Body {
    /// Metres from the line it rolls about up to its centre of mass.
    pub height: f32,
    /// The square of its radius of gyration about its own centre, m².
    pub gyration: f32,
    /// Its mass, tonnes: only the friction depends on it.
    pub mass: f32,
    /// The bogies' `SuspensionStiffness` and `SuspensionDamping`, per unit of mass (1/s², 1/s).
    /// A stiffness of 0 holds the body to the bogies.
    pub stiffness: f32,
    pub damping: f32,
}

impl Body {
    /// The body as the game builds it from the blueprint: a box of the collision size whose
    /// middle is `centre` metres above the line it rolls about, weighted by `EaseOfDerailment`.
    pub fn new(
        mass: f32,
        [width, height]: [f32; 2],
        centre: f32,
        ease_of_derailment: f32,
        [stiffness, damping]: [f32; 2],
    ) -> Self {
        // An empty mass counts as 40 t, and the bogies take half of it.
        let mass = if mass == 0.0 { 40.0 } else { mass } / 2.0;
        Self {
            height: centre + (4.0 * ease_of_derailment - 2.0) * height,
            gyration: (width * width + height * height) / 12.0,
            mass,
            stiffness,
            damping,
        }
    }
}

/// A bogie under the body.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Support {
    /// Radians.
    pub roll: f32,
    /// Radians a second.
    pub rate: f32,
}

// ASSUMPTION(Q124): a body starts upright on its bogies.
/// The body's roll and how fast it is changing.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Roll {
    /// Radians from upright.
    pub angle: f32,
    /// Radians a second.
    pub rate: f32,
}

impl Roll {
    /// Moves on by one step, with the line it rolls about accelerating `sideways` m/s² to the
    /// right. `supports` are the front and rear bogie.
    pub fn step(&mut self, body: &Body, supports: [Support; 2], sideways: f32) {
        let dt = STEP as f32;
        if body.stiffness <= 0.0 {
            *self = Self {
                angle: supports[0].roll,
                rate: supports[0].rate,
            };
            return;
        }
        let arm = body.gyration + body.height * body.height;
        if arm <= 0.0 {
            return;
        }
        let (sin, cos) = self.angle.sin_cos();
        self.rate += dt * body.height * (GRAVITY * sin + sideways * cos) / arm;
        self.rate *= 1.0 - DAMPING * dt;

        // The spring at a limit, as a softness and the share of the overshoot taken back.
        let give = 1.0 / (dt * body.damping + dt * dt * body.stiffness);
        let back = body.stiffness / (body.damping + dt * body.stiffness);
        let most_friction = FRICTION * dt / (body.mass * arm);
        let mut friction = [0.0_f32; 2];
        let mut pushed = [0.0_f32; 2];
        for _ in 0..PASSES {
            for (at, support) in supports.iter().enumerate() {
                let wanted = friction[at] - (self.rate - support.rate);
                let total = wanted.clamp(-most_friction, most_friction);
                self.rate += total - friction[at];
                friction[at] = total;

                let apart = self.angle - support.roll;
                let over = apart.abs() - PLAY;
                if over <= 0.0 {
                    continue;
                }
                let side = 1.0_f32.copysign(apart);
                let closing = side * (self.rate - support.rate);
                let change = -(closing + back * over + give * pushed[at]) / (1.0 + give);
                // It only ever pushes back.
                let total = (pushed[at] + change).min(0.0);
                self.rate += side * (total - pushed[at]);
                pushed[at] = total;
            }
        }
        self.angle += self.rate * dt;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A shipped coach: 2.7 m wide, the middle of a 2 m box 2.8 m up.
    fn coach() -> Body {
        Body::new(73.2, [2.5, 2.0], 2.8, 0.4375, [8e9, 6e7])
    }

    fn run(roll: &mut Roll, support: f32, sideways: f32, seconds: f32) {
        let support = Support {
            roll: support,
            rate: 0.0,
        };
        for _ in 0..(seconds / STEP as f32) as u32 {
            roll.step(&coach(), [support; 2], sideways);
        }
    }

    #[test]
    fn the_weight_sits_lower_or_higher_by_the_ease_of_derailment() {
        assert!((coach().height - 2.3).abs() < 1e-6);
    }

    #[test]
    fn a_leaning_body_falls_to_its_limit_and_stays() {
        let mut roll = Roll {
            angle: 1e-3,
            rate: 0.0,
        };
        run(&mut roll, 0.0, 0.0, 5.0);
        assert!((roll.angle - PLAY).abs() < 2e-4, "{}", roll.angle);
        assert!(roll.rate.abs() < 1e-4);
    }

    #[test]
    fn friction_holds_a_body_that_barely_leans() {
        let mut roll = Roll {
            angle: 1e-5,
            rate: 0.0,
        };
        run(&mut roll, 0.0, 0.0, 5.0);
        assert!(roll.angle < 2e-5, "{}", roll.angle);
    }

    #[test]
    fn on_cant_it_leans_further_into_the_cant() {
        // 6° of cant, standing still, from upright on the bogies.
        let mut roll = Roll {
            angle: 0.1,
            rate: 0.0,
        };
        run(&mut roll, 0.1, 0.0, 5.0);
        assert!((roll.angle - 0.1 - PLAY).abs() < 2e-4, "{}", roll.angle);
    }

    #[test]
    fn a_curve_taken_fast_tips_it_outwards() {
        // Leaning right, then turning right at 1 m/s²: the body goes over to the left.
        let mut roll = Roll {
            angle: -PLAY,
            rate: 0.0,
        };
        run(&mut roll, 0.0, 1.0, 0.1);
        assert!(roll.angle.abs() < PLAY, "{}", roll.angle);
        run(&mut roll, 0.0, 1.0, 3.0);
        assert!((roll.angle - PLAY).abs() < 2e-4, "{}", roll.angle);
    }

    #[test]
    fn a_twisted_pair_of_bogies_holds_it_between() {
        let support = |roll| Support { roll, rate: 0.0 };
        let mut roll = Roll::default();
        for _ in 0..600 {
            roll.step(&coach(), [support(0.02), support(-0.02)], 0.0);
        }
        assert!(roll.angle.abs() < 0.02, "{}", roll.angle);
    }
}

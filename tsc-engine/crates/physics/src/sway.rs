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
    /// Radians, at the start of the step.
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

        let most_friction = FRICTION * dt / (body.mass * arm);
        for support in supports {
            self.rate += (support.rate - self.rate).clamp(-most_friction, most_friction);
        }
        self.rate = held(body, supports, *self);
        self.angle += self.rate * dt;
    }
}

// ASSUMPTION(Q124): between two stops that both push, the body hangs midway.
/// The rate at the end of a step of a body that would go on as `free`, with the springs of both
/// bogies' limits as they are at that end. The two are solved as one: on a twisted track the
/// bogies can be further apart than the play, and then the body hangs between two stops that both
/// push. Solved in turns, or only once it is past them, it is thrown from one to the other.
fn held(body: &Body, supports: [Support; 2], free: Roll) -> f32 {
    let [stiffness, damping] = [body.stiffness, body.damping].map(f64::from);
    // What a spring takes off the rate for each rad/s, and for each radian the body is past.
    let (by_rate, by_angle) = (STEP * (damping + STEP * stiffness), STEP * stiffness);
    // The rates below and above which each bogie pushes: it only ever pushes back.
    let ends = supports.map(|support| {
        [-1.0, 1.0].map(|side| {
            let past = f64::from(free.angle) - f64::from(support.roll) - side * f64::from(PLAY);
            f64::from(support.rate) - past * by_angle / by_rate
        })
    });
    // How far a rate is above the one the pushes at that rate lead to. It rises evenly between
    // the ends, so the rate sought is where a line between two of them crosses 0.
    let excess = |rate: f64| {
        let pushes = ends.map(|[low, high]| (rate - high).max(0.0) - (low - rate).max(0.0));
        rate - f64::from(free.rate) + by_rate * (pushes[0] + pushes[1])
    };
    let mut ends = [ends[0][0], ends[0][1], ends[1][0], ends[1][1]];
    ends.sort_by(f64::total_cmp);
    let below = ends.iter().rposition(|&rate| excess(rate) <= 0.0);
    let from = below.map_or(ends[0] - 1.0, |at| ends[at]);
    let to = ends.get(below.map_or(0, |at| at + 1)).copied();
    let to = to.unwrap_or(from + 1.0);
    if to <= from {
        return from as f32;
    }
    let (under, over) = (excess(from), excess(to));
    (from - under * (to - from) / (over - under)) as f32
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

    #[test]
    fn a_body_between_bogies_twisted_beyond_the_play_is_not_thrown_about() {
        // The front bogie runs up a cant while the rear one is still on level track.
        let mut roll = Roll {
            angle: PLAY,
            rate: 0.0,
        };
        let mut front = Support {
            roll: 0.0,
            rate: 0.1,
        };
        let level = Support {
            roll: 0.0,
            rate: 0.0,
        };
        for step in 0..50 {
            let before = roll.angle;
            roll.step(&coach(), [front, level], 0.0);
            front.roll += front.rate * STEP as f32;
            let turned = (roll.angle - before).abs();
            assert!(turned < 1.5e-3, "{turned} at step {step}");
        }
        // Midway: both bogies are alike.
        assert!((roll.angle - front.roll / 2.0).abs() < 1e-3, "{roll:?}");
    }

    #[test]
    fn a_body_goes_with_bogies_that_roll_evenly() {
        let mut roll = Roll {
            angle: PLAY,
            rate: 0.0,
        };
        let mut support = Support {
            roll: 0.0,
            rate: 0.1,
        };
        for _ in 0..50 {
            roll.step(&coach(), [support; 2], 0.0);
            support.roll += support.rate * STEP as f32;
        }
        let ahead = roll.angle - support.roll;
        assert!((ahead - PLAY).abs() < 2e-4, "{ahead}");
    }
}

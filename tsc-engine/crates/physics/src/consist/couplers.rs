//! The couplers of a consist: the slack between vehicles and the forces that pass along the train
//! (spec: `consist.md`, "Joint").
//!
//! Each step finds the speeds of all vehicles together. Going from the front car to the last, it
//! keeps every speed the cars so far could end the step with, against the impulse the next coupler
//! would then have to carry. That is a line with a few bends in it: where friction changes sides,
//! and where a coupler meets its limit. Behind the last car the impulse is 0, which picks the
//! answer. So a long train is as stiff as a short one, and no spring or damper is too strong for
//! the step.

use crate::STEP;

/// What holds two vehicles together. The gap is the distance between their coupling pivots.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Coupler {
    /// Metres.
    min: f64,
    max: f64,
    /// Where the spring pulls the gap to, metres.
    target: f64,
    /// kN/m. Without a spring the damper does nothing either.
    spring: f64,
    /// kN·s/m.
    damping: f64,
}

impl Coupler {
    /// No slack at all.
    pub const RIGID: Self = Self {
        min: 0.0,
        max: 0.0,
        target: 0.0,
        spring: 0.0,
        damping: 0.0,
    };

    /// A coupler from its blueprint's numbers: metres, kN/m and kN·s/m. Numbers that make no
    /// sense count as 0, and a `max` below `min` as `min`.
    pub fn new(min: f32, max: f32, target: f32, spring: f32, damping: f32) -> Self {
        let sane = |value: f32| {
            if value.is_finite() {
                f64::from(value.max(0.0))
            } else {
                0.0
            }
        };
        let min = sane(min);
        let max = sane(max).max(min);
        Self {
            min,
            max,
            target: sane(target).clamp(min, max),
            spring: sane(spring),
            damping: sane(damping),
        }
    }

    /// The nearest gap to `gap` that the coupler allows.
    pub(super) fn limit(&self, gap: f64) -> f64 {
        gap.clamp(self.min, self.max)
    }

    /// What it does in a step that starts with this gap.
    pub(super) fn link(&self, gap: f64) -> Link {
        let sprung = self.spring > 0.0;
        Link {
            closest: (self.min - gap) / STEP,
            widest: (self.max - gap) / STEP,
            // The spring acts on the gap at the end of the step, so that it cannot overshoot.
            stiffness: if sprung {
                STEP * (self.spring * STEP + self.damping)
            } else {
                0.0
            },
            pull: if sprung {
                STEP * self.spring * (gap - self.target)
            } else {
                0.0
            },
        }
    }
}

/// A coupler during one step, by how fast it opens (the speed of the car in front less that of
/// the one behind).
#[derive(Debug, Clone, Copy)]
pub(super) struct Link {
    /// The limits of the opening speed, m/s: at them the gap ends the step at its own limits.
    closest: f64,
    widest: f64,
    /// Impulse for each m/s of opening, and the impulse at none, kN·s.
    stiffness: f64,
    pull: f64,
}

/// A car during one step.
#[derive(Debug, Clone, Copy)]
pub(super) struct Body {
    /// Tonnes.
    pub mass: f64,
    /// The speed it would reach with no friction and no couplers, m/s.
    pub free: f64,
    /// The most impulse its friction and brakes can give against its motion, kN·s.
    pub friction: f64,
}

/// One way the cars so far could end the step.
#[derive(Clone)]
struct Point {
    /// What the coupler behind them carries, kN·s; positive pulls.
    impulse: f64,
    speeds: Vec<f64>,
}

impl Point {
    fn last(&self) -> f64 {
        self.speeds.last().copied().unwrap_or(0.0)
    }

    fn between(&self, other: &Self, share: f64) -> Self {
        let mix = |a: f64, b: f64| a + (b - a) * share;
        Self {
            impulse: mix(self.impulse, other.impulse),
            speeds: self
                .speeds
                .iter()
                .zip(&other.speeds)
                .map(|(&a, &b)| mix(a, b))
                .collect(),
        }
    }
}

/// The index of the first point where `value`, which never falls along the curve, is 0. Adds the
/// point if the curve has none there.
fn cut(curve: &mut Vec<Point>, value: impl Fn(&Point) -> f64) -> usize {
    let Some(index) = curve.iter().position(|point| value(point) >= 0.0) else {
        return curve.len() - 1;
    };
    let after = value(&curve[index]);
    if index > 0 && after > 0.0 {
        let before = value(&curve[index - 1]);
        let point = curve[index - 1].between(&curve[index], before / (before - after));
        curve.insert(index, point);
    }
    index
}

/// The speeds of all cars at the end of the step. `links` are the couplers behind each car but
/// the last.
pub(super) fn solve(bodies: &[Body], links: &[Link]) -> Vec<f64> {
    // No car can end up faster than this, either way.
    let bound = bodies.iter().map(|b| b.free.abs()).fold(1.0, f64::max)
        + links
            .iter()
            .map(|link| link.closest.abs().max(link.widest.abs()))
            .sum::<f64>()
        + 1.0;
    // From the fastest to the slowest, so from pushing to pulling on the next car.
    let mut curve: Vec<_> = [bound, -bound]
        .map(|speed| Point {
            impulse: 0.0,
            speeds: vec![speed],
        })
        .into();
    for (index, body) in bodies.iter().enumerate() {
        if let Some(link) = index.checked_sub(1).and_then(|ahead| links.get(ahead)) {
            pass_link(&mut curve, link);
        }
        pass_body(&mut curve, body);
    }
    let end = cut(&mut curve, |point| point.impulse);
    curve.swap_remove(end).speeds
}

/// Adds the car behind `link`: for each impulse, how fast it goes.
fn pass_link(curve: &mut Vec<Point>, link: &Link) {
    if link.stiffness > 0.0 {
        let impulse_at = |opening: f64| link.pull + link.stiffness * opening;
        for limit in [link.closest, link.widest] {
            cut(curve, |point| point.impulse - impulse_at(limit));
        }
        for point in curve {
            let opening = (point.impulse - link.pull) / link.stiffness;
            // Not `clamp`, which panics on limits that are not numbers.
            let opening = opening.max(link.closest).min(link.widest);
            point.speeds.push(point.last() - opening);
        }
        return;
    }
    // Loose between its limits: it carries nothing until it is at one of them.
    let loose = cut(curve, |point| point.impulse);
    if link.closest != link.widest {
        curve.insert(loose, curve[loose].clone());
    }
    for (index, point) in curve.iter_mut().enumerate() {
        let opening = if index <= loose {
            link.closest
        } else {
            link.widest
        };
        point.speeds.push(point.last() - opening);
    }
}

/// Takes what the last car needs for its change of speed out of the impulse.
fn pass_body(curve: &mut Vec<Point>, body: &Body) {
    let still = cut(curve, |point| -point.last());
    if body.friction > 0.0 {
        curve.insert(still, curve[still].clone());
    }
    for (index, point) in curve.iter_mut().enumerate() {
        let against = if index <= still {
            body.friction
        } else {
            -body.friction
        };
        point.impulse -= body.mass * (point.last() - body.free) + against;
    }
}

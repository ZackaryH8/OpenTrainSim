//! How people walk: along a way, to a place, and clear of edges, obstacles and each other. After
//! OpenSteer, which the original uses.

use glam::Vec2;

use crate::ground::Ground;

/// Metres round a person that others keep out of.
pub(crate) const RADIUS: f32 = 0.35;
/// Seconds people look ahead.
const AHEAD: f32 = 3.0;
/// The most anything can pull, metres per second squared.
const STRONGEST: f32 = 25.0;
/// Two people whose directions agree more than this go the same way.
const PARALLEL: f32 = 0.707;
/// How much of the strongest pull is forwards when it turns away from an edge or an obstacle.
const FORWARDS: f32 = 0.75;

/// Someone who walks.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Walker {
    pub place: Vec2,
    /// Unit vector.
    pub ahead: Vec2,
    /// Metres per second.
    pub speed: f32,
    pub top_speed: f32,
    /// What pulled lately.
    pub pull: Vec2,
}

/// A way to walk, by its corners.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Way {
    pub corners: Vec<Vec2>,
    /// How far from it is still on it.
    pub radius: f32,
    /// Found over the grid, so it is clear of edges and obstacles by itself.
    pub checked: bool,
}

impl Way {
    pub fn end(&self) -> Vec2 {
        self.corners.last().copied().unwrap_or_default()
    }

    /// How far along the way the point nearest to `place` is, and how far `place` is from it.
    fn along(&self, place: Vec2) -> (f32, f32) {
        let mut best = (0.0, f32::INFINITY);
        let mut start = 0.0;
        for pair in self.corners.windows(2) {
            let side = pair[1] - pair[0];
            let long = side.length();
            let ahead = side.normalize_or_zero();
            let at = (place - pair[0]).dot(ahead).clamp(0.0, long);
            let away = (pair[0] + ahead * at).distance(place);
            if away < best.1 {
                best = (start + at, away);
            }
            start += long;
        }
        best
    }

    fn at(&self, mut metres: f32) -> Vec2 {
        for pair in self.corners.windows(2) {
            let long = pair[0].distance(pair[1]);
            if metres < long {
                return pair[0].lerp(pair[1], metres / long);
            }
            metres -= long;
        }
        self.end()
    }
}

impl Walker {
    fn velocity(&self) -> Vec2 {
        self.ahead * self.speed
    }

    fn right(&self) -> Vec2 {
        -self.ahead.perp()
    }

    /// The pull towards a place.
    pub fn seek(&self, place: Vec2) -> Vec2 {
        (place - self.place).clamp_length_max(self.top_speed) - self.velocity()
    }

    /// The pull back to a way, and along it. Nothing while walking on would stay on it.
    pub fn follow(&self, way: &Way) -> Vec2 {
        let (now, _) = way.along(self.place);
        let soon = self.place + self.velocity() * AHEAD;
        let (then, away) = way.along(soon);
        if now < then && away < way.radius {
            return Vec2::ZERO;
        }
        self.seek(way.at(now + AHEAD * self.speed))
    }

    /// The pull that brings it to its top speed.
    pub fn walk_on(&self) -> Vec2 {
        if self.speed < self.top_speed {
            self.ahead
        } else {
            Vec2::ZERO
        }
    }

    /// The strongest pull to the side of its way that `towards` is on, and on along it.
    fn turn(&self, towards: Vec2) -> Vec2 {
        let aside = towards - self.ahead * towards.dot(self.ahead);
        (aside.normalize_or_zero() + self.ahead * FORWARDS) * STRONGEST
    }

    /// The pull along an edge of the platform that it is about to walk over.
    pub fn avoid_edges(&self, ground: &Ground) -> Vec2 {
        /// Part of an edge by which it is longer at each end.
        const SPARE: f32 = 0.005;
        let soon = self.place + self.ahead * self.speed * AHEAD;
        let mut met = ground.edges().filter(|[a, b]| {
            let side = b - a;
            let is_over = |place: Vec2| {
                let part = (place - a).dot(side) / side.length_squared().max(1e-6);
                side.perp_dot(place - a) < 0.0 && (-SPARE..=1.0 + SPARE).contains(&part)
            };
            !is_over(self.place) && is_over(soon)
        });
        met.next().map_or(Vec2::ZERO, |[a, b]| self.turn(b - a))
    }

    /// The pull away from the middle of an obstacle that is in its way.
    pub fn avoid_obstacles(&self, ground: &Ground) -> Vec2 {
        let path = self.ahead * self.speed * AHEAD;
        let mut met = ground.obstacles.iter();
        let met = met.find(|one| one.is_met(self.place, path));
        met.map_or(Vec2::ZERO, |one| self.turn(self.place - one.middle))
    }

    /// The pull aside for the one of the `others` it would first come too near to.
    pub fn avoid(&self, others: impl Iterator<Item = Walker>) -> Vec2 {
        let mut first: Option<(f32, Walker)> = None;
        for other in others {
            let away = self.place - other.place;
            if away.length_squared() < (2.0 * RADIUS).powi(2) {
                // Too near as it is: slide past, if that is where it is going.
                let aside = away - self.ahead * away.dot(self.ahead);
                if away.dot(self.ahead) < 0.0 {
                    let right = aside.dot(self.right()) >= 0.0;
                    return self.right() * if right { 1.0 } else { -1.0 };
                }
                continue;
            }
            let moving = other.velocity() - self.velocity();
            let speed = moving.length_squared();
            if speed < 1e-6 {
                continue;
            }
            let time = away.dot(moving) / speed;
            let nearest = (away - moving * time).length();
            let sooner = first.is_none_or(|(before, _)| time < before);
            if (0.0..AHEAD).contains(&time) && nearest < 2.0 * RADIUS && sooner {
                first = Some((time, other));
            }
        }
        let Some((time, other)) = first else {
            return Vec2::ZERO;
        };
        let agree = self.ahead.dot(other.ahead);
        let turn = if agree.abs() > PARALLEL {
            // Head on or side by side: away from where the other is or will be.
            let later = if agree < 0.0 { time } else { 0.0 };
            let there = other.place + other.velocity() * later;
            if (there - self.place).dot(self.right()) > 0.0 {
                -1.0
            } else {
                1.0
            }
        } else if self.speed <= other.speed || other.speed < 0.1 {
            // Behind the one that crosses.
            if self.right().dot(other.velocity()) > 0.0 {
                -1.0
            } else {
                1.0
            }
        } else {
            return Vec2::ZERO;
        };
        self.right() * turn
    }

    /// Slows down to a stand.
    pub fn brake(&mut self, seconds: f32) {
        self.speed = (self.speed - self.top_speed * 3.0 * seconds).max(0.0);
        self.place += self.velocity() * seconds;
        self.pull = Vec2::ZERO;
    }

    /// Moves on for a time with something pulling at it.
    pub fn step(&mut self, pull: Vec2, seconds: f32) {
        let pull = self.turnable(pull).clamp_length_max(STRONGEST);
        // What it does changes no faster than this.
        let share = (9.0 * seconds).clamp(0.15, 0.4);
        self.pull = self.pull.lerp(pull, share);
        let velocity = self.velocity() + self.pull * seconds;
        let velocity = velocity.clamp_length_max(self.top_speed);
        self.speed = velocity.length();
        if let Some(ahead) = velocity.try_normalize() {
            self.ahead = ahead;
        }
        self.place += velocity * seconds;
    }

    /// A slow walker can hardly be pulled aside or back.
    fn turnable(&self, pull: Vec2) -> Vec2 {
        let slow = 0.2 * self.top_speed;
        let long = pull.length();
        if self.speed > slow || long < 1e-6 {
            return pull;
        }
        let least = 1.0 - 2.0 * (self.speed / slow).powi(20);
        let agree = pull.dot(self.ahead) / long;
        if agree >= least {
            return pull;
        }
        let aside = pull - self.ahead * pull.dot(self.ahead);
        let aside = aside.try_normalize().unwrap_or(self.right());
        (self.ahead * least + aside * (1.0 - least * least).max(0.0).sqrt()) * long
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ground::Obstacle;
    use crate::ground::tests::line;

    fn walker(place: Vec2, ahead: Vec2, speed: f32) -> Walker {
        Walker {
            place,
            ahead,
            speed,
            top_speed: 1.5,
            pull: Vec2::ZERO,
        }
    }

    #[test]
    fn a_way_is_followed_round_its_corners() {
        let corners = [[0.0, 0.0], [0.0, 10.0], [8.0, 10.0]].map(Vec2::from);
        let way = Way {
            corners: corners.to_vec(),
            radius: 0.4,
            checked: true,
        };
        let mut one = walker(Vec2::ZERO, Vec2::Y, 0.0);
        let mut seconds = 0.0;
        while one.place.distance(way.end()) > 1.6 {
            let pull = one.follow(&way);
            let pull = if pull == Vec2::ZERO {
                one.walk_on()
            } else {
                pull
            };
            one.step(pull, 1.0 / 30.0);
            assert!(way.along(one.place).1 < 2.0, "{one:?}");
            assert!(one.speed <= 1.501);
            seconds += 1.0 / 30.0;
            assert!(seconds < 25.0, "{one:?}");
        }
        assert!(seconds > 9.0);
    }

    #[test]
    fn people_step_aside_for_each_other() {
        let one = walker(Vec2::ZERO, Vec2::Y, 1.5);
        // Head on, a little to the right: so to the left.
        let other = walker(Vec2::new(0.1, 4.0), -Vec2::Y, 1.5);
        assert!(one.avoid([other].into_iter()).x < 0.0);
        // Behind, far ahead, and well to the side.
        for place in [[0.0, -2.0], [0.0, 30.0], [3.0, 2.0]] {
            let other = walker(place.into(), Vec2::Y, 0.0);
            assert_eq!(one.avoid([other].into_iter()), Vec2::ZERO);
        }
    }

    #[test]
    fn nobody_walks_off_the_edge() {
        let ground = Ground::new(line(40), 4.0, &[], Vec::new());
        let on = |x, ahead: Vec2| walker(Vec2::new(x, 10.0), ahead.normalize(), 1.5);
        assert_eq!(on(0.0, Vec2::Y).avoid_edges(&ground), Vec2::ZERO);
        // Anticlockwise: up the right side, down the left.
        assert!(on(0.0, Vec2::new(0.8, 0.6)).avoid_edges(&ground).y > 0.0);
        assert!(on(0.0, Vec2::new(-0.8, 0.0)).avoid_edges(&ground).y < 0.0);
        // Someone outside already may come in.
        assert_eq!(on(-3.0, Vec2::X).avoid_edges(&ground), Vec2::ZERO);
        let mut one = on(0.0, Vec2::new(0.6, 0.8));
        for _ in 0..300 {
            let pull = one.avoid_edges(&ground);
            one.step(pull, 1.0 / 30.0);
            assert!(one.place.x < 2.0, "{one:?}");
            // It never stops for that.
            assert!(one.speed > 1.0, "{one:?}");
        }
    }

    #[test]
    fn a_long_obstacle_only_counts_where_it_is() {
        let wall = Obstacle {
            middle: Vec2::new(1.0, 20.0),
            along: Vec2::Y,
            half: Vec2::new(10.0, 0.2),
            origin: Vec2::new(1.0, 20.0),
        };
        let ground = Ground::new(line(40), 6.0, &[], vec![wall]);
        // Beside it, along it.
        let beside = walker(Vec2::new(0.0, 15.0), Vec2::Y, 1.5);
        assert_eq!(beside.avoid_obstacles(&ground), Vec2::ZERO);
        // Straight at it, a little before its middle: back that way.
        let at_it = walker(Vec2::new(-1.0, 19.0), Vec2::X, 1.5);
        let pull = at_it.avoid_obstacles(&ground);
        assert!(pull.x > 0.0 && pull.y < 0.0, "{pull}");
    }

    #[test]
    fn braking_stops() {
        let mut one = walker(Vec2::ZERO, Vec2::Y, 1.5);
        for _ in 0..60 {
            one.brake(1.0 / 60.0);
        }
        assert_eq!(one.speed, 0.0);
        assert!(one.place.y < 0.5);
    }
}

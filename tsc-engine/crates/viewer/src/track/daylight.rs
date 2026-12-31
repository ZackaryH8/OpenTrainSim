//! How far daylight gets into a swept tunnel (spec: `tsc-spec/specs/environment.md`, "Dark tunnels").

use world::PathPoint;

use super::{Piece, point_at};

/// The original puts a ring of corners this far inside each end, if none is nearer. Metres.
const REACH: f32 = 9.0;
/// Rings closer than this are one.
const CLOSE: f32 = 0.001;

/// How much daylight there is along a sweep.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Daylight {
    Everywhere,
    /// All of it at the first and the last of these places, and none between the other two.
    AtEnds([f32; 4]),
}

impl Daylight {
    /// For a tunnel with rings of corners at these places along the line.
    pub fn of_tunnel(rings: &[f32]) -> Self {
        let &[first, second, .., before, last] = rings else {
            return match *rings {
                [first, middle, last] => Self::between(first, [middle; 2], last),
                [first, last] => Self::between(first, [last, first], last),
                _ => Self::Everywhere,
            };
        };
        Self::between(first, [second, before], last)
    }

    /// `inner` are the rings next to the ends.
    fn between(first: f32, [second, before]: [f32; 2], last: f32) -> Self {
        let long = |step: f32| step >= REACH;
        let mut rings = vec![second, before];
        if long(second - first) {
            rings.push(first + REACH);
        }
        if long(last - before) {
            rings.push(last - REACH);
        }
        rings.retain(|&at| at > first + CLOSE && at < last - CLOSE);
        let nearest = rings.iter().copied().reduce(f32::min);
        let furthest = rings.iter().copied().reduce(f32::max);
        match nearest.zip(furthest) {
            Some((nearest, furthest)) => Self::AtEnds([first, nearest, furthest, last]),
            // Nothing but the two ends, which are both open.
            None => Self::Everywhere,
        }
    }

    /// From 0 to 1.
    pub fn at(self, at: f32) -> f32 {
        let Self::AtEnds([first, nearest, furthest, last]) = self else {
            return 1.0;
        };
        let start = (nearest - at) / (nearest - first);
        let finish = (at - furthest) / (last - furthest);
        start.max(finish).clamp(0.0, 1.0)
    }

    /// Adds the rings where it is dark from, if they are missing.
    pub fn add_rings(self, points: &mut Vec<PathPoint>, piece: &Piece) {
        let Self::AtEnds([_, nearest, furthest, _]) = self else {
            return;
        };
        for at in [nearest, furthest] {
            let next = points.partition_point(|point| point.at < at - CLOSE);
            let there = points.get(next).is_some_and(|p| p.at <= at + CLOSE);
            if !there && let Some(point) = point_at(piece.curves, piece.heights, at) {
                points.insert(next, point);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_straight_tunnel_is_dark_nine_metres_in() {
        let light = Daylight::of_tunnel(&[100.0, 200.0]);
        assert_eq!(light, Daylight::AtEnds([100.0, 109.0, 191.0, 200.0]));
        assert_eq!(
            [100.0, 109.0, 150.0, 191.0, 200.0].map(|at| light.at(at)),
            [1.0, 0.0, 0.0, 0.0, 1.0]
        );
        assert!((light.at(104.5) - 0.5).abs() < 1e-5);
    }

    #[test]
    fn the_first_ring_of_a_curve_is_dark_already() {
        let light = Daylight::of_tunnel(&[0.0, 4.0, 8.0, 12.0, 16.0]);
        assert_eq!(light, Daylight::AtEnds([0.0, 4.0, 12.0, 16.0]));
    }

    #[test]
    fn the_rings_of_a_short_tunnel_cross() {
        let light = Daylight::of_tunnel(&[0.0, 12.0]);
        assert_eq!(light, Daylight::AtEnds([0.0, 3.0, 9.0, 12.0]));
        // Too short for any ring inside.
        assert_eq!(Daylight::of_tunnel(&[0.0, 5.0]), Daylight::Everywhere);
    }
}

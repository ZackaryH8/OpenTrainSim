//! How long a curve really is on the ground.
//!
//! A line beside a clothoid that is followed towards its straight end is measured wrong by the game
//! and in the files (see [`Spiral::at`](super::Spiral::at)): up to 2% too short or too long, and
//! most at the sharp end. Whatever moves at a steady speed has to go by the true length.

use super::{Curve, CurveShape, Spiral};

impl Curve {
    /// Whether its own measure differs from metres on the ground.
    fn is_stretched(&self) -> bool {
        matches!(self.shape, CurveShape::Easement { offset, traversal_sign, .. }
            if offset != 0.0 && traversal_sign < 0.0)
    }

    /// Metres on the ground from the start of the curve to `at`.
    fn metres(&self, at: f64) -> f64 {
        let CurveShape::Easement {
            sharpness,
            offset,
            l0,
            traversal_sign,
            ..
        } = self.shape
        else {
            return at;
        };
        if !self.is_stretched() {
            return at;
        }
        let [sharpness, offset, l0, way] = [sharpness, offset, l0, traversal_sign].map(f64::from);
        let spiral = Spiral {
            sharpness,
            offset,
            way,
        };
        // The clothoid is off by offset × angle one way, and the line is by as much the other way.
        let true_length = |at: f64| 2.0 * spiral.beside(at) - at;
        true_length(l0) - true_length(l0 - at)
    }
}

/// How many metres on the ground there are between two places on a ribbon, beyond the ones it is
/// measured by.
pub fn stretch(curves: &[Curve], from: f32, to: f32) -> f32 {
    let (from, to) = (from.min(to), from.max(to));
    let mut start = 0.0;
    let mut more = 0.0;
    for curve in curves {
        let end = start + curve.length;
        if start >= to {
            break;
        }
        if end > from && curve.is_stretched() {
            let [a, b] = [from, to].map(|at| f64::from((at - start).clamp(0.0, curve.length)));
            more += curve.metres(b) - curve.metres(a) - (b - a);
        }
        start = end;
    }
    more as f32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Position;

    /// Of a real route: the second track of a curve, from the bend to the straight.
    fn easement(offset: f32, way: f32) -> Curve {
        Curve {
            start: Position {
                tile: [0, 0],
                offset: [0.0; 2],
            },
            direction: [0.0, 1.0],
            length: 243.0,
            shape: CurveShape::Easement {
                sharpness: 4.65109e-6,
                offset,
                l0: if way < 0.0 { 243.0 } else { 0.0 },
                curve_sign: 1.0,
                traversal_sign: way,
                l0_offset: [0.0; 4],
                l0_tangent: [0.0; 2],
            },
        }
    }

    #[test]
    fn the_stretch_is_what_the_points_are_apart() {
        for (offset, way) in [(8.0, -1.0), (-3.5, -1.0), (3.5, 1.0), (0.0, -1.0)] {
            let curve = easement(offset, way);
            for from in [0.0_f32, 100.0, 240.0] {
                let [a, b] = [from, from + 3.0].map(|at| curve.at(at).position);
                let apart = (a[0] - b[0]).hypot(a[1] - b[1]) as f32;
                let found = 3.0 + stretch(&[curve], from, from + 3.0);
                assert!(
                    (found - apart).abs() < 5e-4,
                    "{offset} {from}: {found} {apart}"
                );
            }
        }
        // It is far from nothing at the sharp end.
        assert!(stretch(&[easement(8.0, -1.0)], 0.0, 3.0) > 0.05);
        assert_eq!(stretch(&[easement(8.0, 1.0)], 0.0, 243.0), 0.0);
    }
}

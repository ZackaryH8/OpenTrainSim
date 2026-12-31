//! A named list of points read as a piecewise linear function, as the sound controls use it.

/// A named list of (x, y) points, read as a piecewise linear function.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Curve {
    pub name: String,
    pub points: Vec<(f32, f32)>,
}

impl Curve {
    /// The value at `x` (IDA: the curve lookup at 0x1807ac290).
    ///
    /// No points give 1. At or before the first point, the first `y`. Past the last point, the
    /// last `y`. Between two points they are interpolated linearly; at an `x` shared by two points
    /// the earlier one's `y` is given. Points are expected in ascending `x`.
    pub fn eval(&self, x: f32) -> f32 {
        let p = &self.points;
        let Some(&(x0, y0)) = p.first() else {
            return 1.0;
        };
        if x0 >= x {
            return y0;
        }
        // First point at or after `x`.
        let Some(i) = (1..p.len()).find(|&i| p[i].0 >= x) else {
            return p[p.len() - 1].1;
        };
        let (xa, ya) = p[i - 1];
        let (xb, yb) = p[i];
        if xa == xb {
            yb
        } else if x == xa {
            ya
        } else if x == xb {
            yb
        } else {
            (x - xa) / (xb - xa) * (yb - ya) + ya
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn curve(points: &[(f32, f32)]) -> Curve {
        Curve {
            name: String::new(),
            points: points.to_vec(),
        }
    }

    #[test]
    fn empty_is_one() {
        assert_eq!(curve(&[]).eval(5.0), 1.0);
    }

    #[test]
    fn clamps_and_interpolates() {
        let c = curve(&[(0.0, 1.0), (0.5, 0.7), (1.0, 0.0)]);
        assert_eq!(c.eval(-3.0), 1.0);
        assert_eq!(c.eval(0.0), 1.0);
        assert!((c.eval(0.25) - 0.85).abs() < 1e-6);
        assert_eq!(c.eval(0.5), 0.7);
        assert!((c.eval(0.75) - 0.35).abs() < 1e-6);
        assert_eq!(c.eval(1.0), 0.0);
        assert_eq!(c.eval(9.0), 0.0);
    }

    #[test]
    fn a_step_gives_the_earlier_value_at_its_x() {
        let c = curve(&[(0.0, 0.0), (1.0, 0.2), (1.0, 0.9), (2.0, 1.0)]);
        assert_eq!(c.eval(1.0), 0.2);
        assert!((c.eval(1.5) - 0.95).abs() < 1e-6);
    }
}

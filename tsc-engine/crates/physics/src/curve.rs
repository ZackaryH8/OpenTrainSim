//! A curve of points read as straight lines between them, used for forces and rates.

/// Straight lines between points, and the nearest end value outside them.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Curve {
    points: Vec<[f32; 2]>,
}

impl Curve {
    /// Points as `[x, y]`, in any order. Ones with a `NaN` are dropped.
    pub fn new(mut points: Vec<[f32; 2]>) -> Self {
        points.retain(|p| !p[0].is_nan() && !p[1].is_nan());
        points.sort_by(|a, b| a[0].total_cmp(&b[0]));
        Self { points }
    }

    pub fn is_empty(&self) -> bool {
        self.points.is_empty()
    }

    /// 0 for a curve without points.
    pub fn at(&self, x: f32) -> f32 {
        let (Some(first), Some(last)) = (self.points.first(), self.points.last()) else {
            return 0.0;
        };
        if x.is_nan() || x <= first[0] {
            return first[1];
        }
        if x >= last[0] {
            return last[1];
        }
        let after = self.points.partition_point(|p| p[0] <= x);
        let ([x0, y0], [x1, y1]) = (self.points[after - 1], self.points[after]);
        y0 + (y1 - y0) * (x - x0) / (x1 - x0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_between_points_and_flat_outside() {
        let curve = Curve::new(vec![[25.0, 42.0], [0.0, 42.0], [30.0, 37.0], [40.0, 28.0]]);
        assert_eq!(curve.at(-5.0), 42.0);
        assert_eq!(curve.at(12.0), 42.0);
        assert_eq!(curve.at(30.0), 37.0);
        assert!((curve.at(35.0) - 32.5).abs() < 1e-5);
        assert_eq!(curve.at(99.0), 28.0);
        assert_eq!(curve.at(f32::NAN), 42.0);
        assert_eq!(Curve::default().at(3.0), 0.0);
    }
}

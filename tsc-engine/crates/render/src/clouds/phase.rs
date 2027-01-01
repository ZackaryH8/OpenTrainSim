//! How the droplets of stratus scatter light: the numbers that its shader looks up.
//!
//! A cloud's droplets throw most light straight on, with a fogbow near 140° and a glory at 180°. The
//! curves here are straight lines between a few angles, in logarithms, within a sixth of those
//! the library has (spec: silverlining-clouds.md, "Stratus").

/// An angle in degrees, and how much red, green and blue light goes that way.
type Knot = [f32; 4];

/// The picture's pixels: one for each tenth of a degree, and from [`MANY`] on [`OFTEN`].
pub(super) const SIZE: [u32; 2] = [2048, 2];
const ANGLES: usize = 1801;
const MANY: usize = 2000;

/// Scattered once.
#[rustfmt::skip]
const ONCE: [Knot; 30] = [
    [0.0, 35700.0, 57900.0, 66800.0],
    [0.2, 25400.0, 33700.0, 35900.0],
    [0.5, 5690.0, 4640.0, 4360.0],
    [0.9, 989.0, 761.0, 698.0],
    [1.3, 316.0, 244.0, 228.0],
    [1.8, 121.0, 96.2, 89.4],
    [2.5, 49.7, 40.7, 38.6],
    [3.3, 26.2, 22.3, 21.3],
    [5.5, 11.7, 10.8, 10.5],
    [51.9, 0.428, 0.437, 0.49],
    [76.3, 0.0563, 0.0551, 0.0551],
    [92.0, 0.0284, 0.0279, 0.0287],
    [109.7, 0.0246, 0.025, 0.0267],
    [110.0, 0.0248, 0.0254, 0.0197],
    [110.3, 0.0246, 0.0256, 0.0301],
    [120.5, 0.0384, 0.0406, 0.0425],
    [125.0, 0.0917, 0.102, 0.107],
    [127.8, 0.0889, 0.0766, 0.0691],
    [130.7, 0.0554, 0.0398, 0.0344],
    [133.0, 0.0465, 0.0318, 0.0283],
    [135.4, 0.0956, 0.0535, 0.0446],
    [138.6, 0.58, 0.475, 0.415],
    [140.5, 0.741, 0.872, 0.911],
    [142.7, 0.303, 0.338, 0.355],
    [149.3, 0.182, 0.19, 0.198],
    [163.1, 0.0849, 0.0861, 0.0836],
    [174.7, 0.0778, 0.0732, 0.0721],
    [178.3, 0.149, 0.123, 0.118],
    [179.7, 0.432, 0.372, 0.377],
    [180.0, 0.755, 0.714, 0.737],
];

/// Scattered twice.
#[rustfmt::skip]
const TWICE: [Knot; 30] = [
    [0.0, 160000.0, 204000.0, 230000.0],
    [0.2, 85400.0, 87500.0, 91400.0],
    [0.5, 20000.0, 14600.0, 13800.0],
    [0.7, 9040.0, 6330.0, 5970.0],
    [1.1, 3130.0, 2280.0, 2170.0],
    [1.6, 1480.0, 1150.0, 1110.0],
    [2.3, 861.0, 723.0, 707.0],
    [3.2, 614.0, 546.0, 540.0],
    [6.5, 398.0, 376.0, 377.0],
    [54.8, 12.7, 12.1, 12.2],
    [68.6, 6.49, 6.35, 6.44],
    [78.4, 5.98, 5.81, 5.88],
    [85.7, 9.24, 9.56, 9.76],
    [91.8, 8.29, 7.4, 7.25],
    [94.3, 9.83, 7.6, 7.17],
    [96.2, 14.1, 10.1, 8.95],
    [98.5, 22.1, 18.9, 17.0],
    [101.0, 23.8, 25.8, 26.4],
    [130.8, 10.2, 9.99, 10.1],
    [135.6, 11.5, 10.5, 10.4],
    [139.6, 14.6, 14.4, 14.7],
    [142.1, 8.23, 8.21, 8.54],
    [144.3, 6.6, 6.48, 6.65],
    [162.4, 1.92, 1.72, 1.73],
    [174.7, 1.17, 0.933, 0.915],
    [177.2, 1.28, 0.951, 0.917],
    [179.2, 1.66, 1.27, 1.26],
    [179.8, 1.31, 1.05, 1.09],
    [179.9, 1.04, 0.892, 0.94],
    [180.0, 0.569, 0.51, 0.544],
];

/// For light scattered many times, by how steeply the sun stands, from straight up to straight down:
/// how fast it dies away (b, c and κ) and how much goes on and back (t and r), after Bouthors and
/// others (2008).
#[rustfmt::skip]
const OFTEN: [[f32; 5]; 10] = [
    [1.1796, 0.0138, 0.0265, 0.8389, 0.0547],
    [1.1293, 0.0154, 0.0262, 0.8412, 0.0547],
    [1.1382, 0.0131, 0.0272, 0.8334, 0.0552],
    [1.0953, 0.0049, 0.0294, 0.8208, 0.0564],
    [0.9808, 0.0012, 0.0326, 0.801, 0.0603],
    [0.9077, 0.0047, 0.0379, 0.7774, 0.0705],
    [0.7987, 0.0207, 0.0471, 0.7506, 0.0984],
    [0.6629, 0.0133, 0.0616, 0.7165, 0.17],
    [0.5042, 0.028, 0.07, 0.7149, 0.3554],
    [0.3021, 0.0783, 0.07, 0.1, 0.95],
];

/// The logarithms of `knots` at each tenth of a degree.
fn curve(knots: &[Knot]) -> impl Iterator<Item = [f32; 4]> + '_ {
    (0..ANGLES).map(|tenth| {
        let angle = tenth as f32 / 10.0;
        let after = knots.partition_point(|knot| knot[0] <= angle);
        let after = after.clamp(1, knots.len() - 1);
        let (from, to) = (knots[after - 1], knots[after]);
        let along = ((angle - from[0]) / (to[0] - from[0])).clamp(0.0, 1.0);
        let at = |i: usize| from[i].ln() + (to[i].ln() - from[i].ln()) * along;
        [at(1), at(2), at(3), 0.0]
    })
}

/// The picture's pixels, row after row.
pub(super) fn pixels() -> Vec<[f32; 4]> {
    let width = SIZE[0] as usize;
    let mut pixels = vec![[0.0; 4]; 2 * width];
    for (row, knots) in pixels.chunks_exact_mut(width).zip([&ONCE, &TWICE]) {
        for (pixel, value) in row.iter_mut().zip(curve(knots)) {
            *pixel = value;
        }
    }
    for (step, [b, c, k, t, r]) in OFTEN.into_iter().enumerate() {
        pixels[MANY + step] = [b, c, k, 0.0];
        pixels[width + MANY + step] = [t, r, 0.0, 0.0];
    }
    pixels
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn light_goes_mostly_straight_on() {
        let pixels = pixels();
        let at = |degrees: usize| pixels[degrees * 10][1].exp();
        assert!((at(0) - 57_900.0).abs() < 10.0);
        assert!(at(20) > 50.0 * at(90));
        // The fogbow and the glory.
        assert!(at(140) > 5.0 * at(130) && at(180) > 5.0 * at(170));
        assert_eq!(pixels[2048 + MANY][..2], [0.8389, 0.0547]);
    }
}

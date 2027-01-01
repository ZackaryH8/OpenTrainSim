//! The sky model of Hosek and Wilkie (2012), with their published XYZ data.

use std::f64::consts::FRAC_PI_2;
use std::sync::LazyLock;

use glam::DVec3;

use crate::spectrum::{GROUND, TURBIDITY};

/// For two albedos and ten turbidities of a channel.
const SETS: usize = 20;
const CONTROLS: usize = 6;
const COEFFICIENTS: usize = 9;

struct Channel {
    shapes: Vec<[f64; COEFFICIENTS]>,
    radiances: Vec<[f64; CONTROLS]>,
}

static DATA: LazyLock<[Channel; 3]> = LazyLock::new(|| {
    let mut rows = include_str!("hosek/xyz.txt")
        .lines()
        .filter(|line| !line.starts_with('#'));
    std::array::from_fn(|_| Channel {
        shapes: rows.by_ref().take(SETS * CONTROLS).map(numbers).collect(),
        radiances: rows.by_ref().take(SETS).map(numbers).collect(),
    })
});

fn numbers<const N: usize>(line: &str) -> [f64; N] {
    let mut parts = line.split(' ').filter_map(|part| part.parse().ok());
    std::array::from_fn(|_| parts.next().unwrap_or_default())
}

/// The sky for one height of the sun: its shape and brightness for X, Y and Z.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) struct Shape {
    pub coefficients: [[f64; COEFFICIENTS]; 3],
    pub radiances: DVec3,
}

impl Shape {
    /// With the sun `height` radians up.
    pub fn new(height: f64) -> Self {
        let along = (height.max(0.0) / FRAC_PI_2).cbrt();
        // Six points of a curve of the fifth degree.
        let weights: [f64; CONTROLS] = std::array::from_fn(|i| {
            let ways = [1.0, 5.0, 10.0, 10.0, 5.0, 1.0][i];
            ways * (1.0 - along).powi(5 - i as i32) * along.powi(i as i32)
        });
        let hazy = TURBIDITY.floor() as usize;
        let rest = TURBIDITY.fract();
        let mut shape = Self::default();
        for (number, channel) in DATA.iter().enumerate() {
            for (albedo, of_albedo) in [(0, 1.0 - GROUND), (1, GROUND)] {
                for (haze, of_haze) in [(hazy - 1, 1.0 - rest), (hazy, rest)] {
                    let set = 10 * albedo + haze;
                    let weight = of_albedo * of_haze;
                    for (i, part) in weights.iter().enumerate() {
                        let row = &channel.shapes[set * CONTROLS + i];
                        for (sum, value) in shape.coefficients[number].iter_mut().zip(row) {
                            *sum += weight * part * value;
                        }
                        shape.radiances[number] += weight * part * channel.radiances[set][i];
                    }
                }
            }
        }
        shape
    }

    /// The light from `up` (the cosine from straight up), at `angle` from the sun.
    pub fn light(&self, up: f64, angle: f64) -> DVec3 {
        let (up, near) = (up.max(0.0), angle.cos());
        let parts = self.coefficients.map(|[a, b, c, d, e, f, g, h, i]| {
            let haze = (1.0 + near * near) / (1.0 + i * i - 2.0 * i * near).powf(1.5);
            (1.0 + a * (b / (up + 0.01)).exp())
                * (c + d * (e * angle).exp() + f * near * near + g * haze + h * up.sqrt())
        });
        DVec3::from(parts) * self.radiances
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_data_is_whole() {
        for channel in DATA.iter() {
            assert_eq!((channel.shapes.len(), channel.radiances.len()), (120, 20));
            assert!(channel.shapes.iter().all(|row| row[8] != 0.0));
        }
        assert_eq!(DATA[0].shapes[0][0], -1.117_001);
        assert_eq!(DATA[0].radiances[0][5], 7.304_788);
    }
}

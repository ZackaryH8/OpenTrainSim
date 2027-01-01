//! The five planets one can see, from the mean shapes of their paths in 1990.

use std::f64::consts::{PI, TAU};

use glam::DVec3;

use super::direction;

/// A planet as a star.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Planet {
    /// As [`super::Heavens::stars`] takes it.
    pub towards: DVec3,
    pub magnitude: f64,
}

/// A path round the sun: years for a turn, longitude in 1990 and nearest the sun, how oval and how
/// wide it is, its slant, where it rises through the ecliptic, and the planet's brightness.
struct Path {
    period: f64,
    epoch: f64,
    nearest: f64,
    oval: f64,
    radius: f64,
    slant: f64,
    node: f64,
    magnitude: f64,
}

const fn path(numbers: [f64; 8]) -> Path {
    let [period, epoch, nearest, oval, radius, slant, node, magnitude] = numbers;
    Path {
        period,
        epoch,
        nearest,
        oval,
        radius,
        slant,
        node,
        magnitude,
    }
}

// Duffett-Smith's elements; angles in degrees.
const EARTH: Path = path([
    1.000_04,
    99.403_308,
    102.768_413,
    0.016_713,
    1.0,
    0.0,
    0.0,
    0.0,
]);
const VENUS: usize = 1;
const PLANETS: [Path; 5] = [
    path([
        0.240_852, 60.750_646, 77.299_833, 0.205_633, 0.387_099, 7.004_540, 48.212_740, -0.42,
    ]),
    path([
        0.615_211,
        88.455_855,
        131.430_236,
        0.006_778,
        0.723_332,
        3.394_535,
        76.589_820,
        -4.40,
    ]),
    path([
        1.880_932,
        240.739_474,
        335.874_939,
        0.093_396,
        1.523_688,
        1.849_736,
        49.480_308,
        -1.52,
    ]),
    path([
        11.863_075,
        90.638_185,
        14.170_747,
        0.048_482,
        5.202_561,
        1.303_613,
        100.353_142,
        -9.40,
    ]),
    path([
        29.471_362,
        287.690_033,
        92.861_407,
        0.055_581,
        9.554_747,
        2.488_980,
        113.576_139,
        -8.88,
    ]),
];

impl Path {
    /// Its longitude round the sun and its distance from it, `days` after 2000.
    fn place(&self, days: f64) -> (f64, f64) {
        // From the start of 1990.
        let turned = (TAU / 365.242_191 * days / self.period).rem_euclid(TAU);
        let (epoch, nearest) = (self.epoch.to_radians(), self.nearest.to_radians());
        let longitude = turned + 2.0 * self.oval * (turned + epoch - nearest).sin() + epoch;
        let reach = self.radius * (1.0 - self.oval * self.oval);
        let distance = reach / (1.0 + self.oval * (longitude - nearest).cos());
        (longitude, distance)
    }
}

/// The planets `days` after noon on 1 January 2000, with the ecliptic at `tilt`.
pub(super) fn all(days: f64, tilt: f64) -> [Planet; 5] {
    let since = days + 3_653.5;
    let (earth, sun) = EARTH.place(since);
    std::array::from_fn(|number| {
        let path = &PLANETS[number];
        let (longitude, distance) = path.place(since);
        let (slant, node) = (path.slant.to_radians(), path.node.to_radians());
        let round = longitude - node;
        let above = (round.sin() * slant.sin()).asin();
        let flat = (round.sin() * slant.cos()).atan2(round.cos()) + node;
        let level = distance * above.cos();
        let seen = if distance < sun {
            let (sine, cosine) = (earth - flat).sin_cos();
            PI + earth + (level * sine / (sun - level * cosine)).atan()
        } else {
            let (sine, cosine) = (flat - earth).sin_cos();
            flat + (sun * sine / (level - sun * cosine)).atan()
        };
        let height =
            (level * above.tan() * (seen - flat).sin() / (sun * (flat - earth).sin())).atan();
        let away = (sun * sun + distance * distance
            - 2.0 * sun * distance * (longitude - earth).cos())
        .sqrt();
        let lit = (1.0 + (seen - longitude).cos()) / 2.0;
        let magnitude = if number == VENUS {
            let angle = (seen - longitude).to_degrees();
            5.0 * (distance * away).log10() - 4.34 + 0.013 * angle + 4.2e-7 * angle.powi(3)
        } else {
            5.0 * (distance * away / lit.sqrt()).log10() + path.magnitude
        };
        Planet {
            towards: glam::DMat3::from_rotation_x(tilt) * direction(seen, height),
            magnitude,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Right ascensions, declinations and magnitudes of the game's own code.
    #[test]
    fn planets_are_where_the_game_has_them() {
        let june = [
            (2.024_29, 0.399_07, -1.761_67),
            (1.163_48, 0.325_44, -14.239_77),
            (3.035_11, 0.058_17, 0.285_95),
            (1.042_41, 0.344_43, -2.051_92),
            (-2.758_14, -0.112_03, 0.917_06),
        ];
        let found = all(8208.5 - 3_653.5, 0.409_093 - 0.000_227 * 0.1247);
        for (planet, (ascension, height, magnitude)) in found.iter().zip(june) {
            let wanted = direction(ascension, height);
            assert!(
                planet.towards.abs_diff_eq(wanted, 1e-4),
                "{planet:?} {wanted}"
            );
            // The library's Venus comes out far too bright when its angle is past a whole turn;
            // either way it is as white as a star gets.
            let same = (planet.magnitude - magnitude).abs() < 0.02;
            assert!(same || magnitude < -14.0, "{planet:?} {magnitude}");
        }
    }
}

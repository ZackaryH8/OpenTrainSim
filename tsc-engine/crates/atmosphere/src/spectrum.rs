//! The light of the sun or moon that comes through the air, and what the air scatters of it:
//! Bird and Riordan's spectral model, with the library's own slip in it.

use std::sync::LazyLock;

use glam::DVec3;

use crate::tables::{MIXED_GAS, OBSERVER, OZONE, SUNLIGHT, WATER};

const SAMPLES: usize = 81;
/// How dusty the air is (`default-turbidity`).
pub(crate) const TURBIDITY: f64 = 2.2;
/// How much of the light the ground sends back (`ground-albedo-hosek`).
pub(crate) const GROUND: f64 = 0.3;

/// What does not depend on where the light comes from, for each sample.
struct Sample {
    /// Micrometres.
    wave: f64,
    /// Outside the air.
    light: f64,
    ozone: f64,
    gas: f64,
    water: f64,
    /// How thick the haze is, and the part of it that scatters.
    haze: f64,
    scatters: f64,
}

static WAVES: LazyLock<[Sample; SAMPLES]> = LazyLock::new(|| {
    let sparse = |list: &[(usize, f64)], sample: usize| {
        list.iter()
            .find(|(at, _)| *at == sample)
            .map_or(0.0, |(_, value)| *value)
    };
    std::array::from_fn(|i| {
        let wave = 0.38 + 0.005 * i as f64;
        // The next entry above the next sample: nothing is blended. The margin is for the decimals.
        let light = SUNLIGHT
            .iter()
            .find(|(at, _)| *at > wave + 0.005 + 1e-9)
            .map_or(0.0, |(_, light)| *light);
        let slope = if wave < 0.5 { 1.0274 } else { 1.206 };
        Sample {
            wave,
            light,
            ozone: OZONE[i],
            gas: sparse(&MIXED_GAS, i),
            water: sparse(&WATER, i),
            haze: (0.04608 * TURBIDITY - 0.04586) * (2.0 * wave).powf(-slope),
            scatters: 0.945 * (-0.095 * (wave / 0.4).ln().powi(2)).exp(),
        }
    })
});

/// What gets through a mass of air: past its molecules, its water, its gases, and the haze's
/// absorbing and scattering parts.
struct Through {
    air: f64,
    water: f64,
    gas: f64,
    taken: f64,
    scattered: f64,
}

impl Sample {
    fn through(&self, mass: f64) -> Through {
        const WATER: f64 = 2.5;
        let wet = self.water * WATER * mass;
        let square = self.wave * self.wave;
        Through {
            air: (-mass / (square * square * (115.6406 - 1.3366 / square))).exp(),
            water: (-0.2385 * wet / (1.0 + 20.07 * wet).powf(0.45)).exp(),
            gas: (-1.41 * self.gas * mass / (1.0 + 118.3 * self.gas * mass).powf(0.45)).exp(),
            taken: (-(1.0 - self.scatters) * self.haze * mass).exp(),
            scattered: (-self.scatters * self.haze * mass).exp(),
        }
    }
}

/// The part of the haze's light that goes on forwards, by the cosine of the zenith angle.
fn forward(cosine: f64) -> f64 {
    let log = 0.35_f64.ln();
    let a = log * (1.459 + log * (0.1595 + 0.4129 * log));
    let b = log * (0.0783 + log * (-0.3824 - 0.5874 * log));
    1.0 - 0.5 * ((a + b * cosine) * cosine).exp()
}

/// The direct and the scattered light of a body at `zenith` radians from straight up, as XYZ, for an
/// eye above `1 - thinned` of the air.
pub(crate) fn light(zenith: f64, thinned: f64) -> [DVec3; 2] {
    /// The air mass the sky's own reflection is worked out for.
    const AVERAGE: f64 = 1.8;
    const OZONE: f64 = 0.35;
    let degrees = zenith.to_degrees();
    if degrees >= 90.0 {
        return [DVec3::ZERO; 2];
    }
    let cosine = zenith.cos();
    let mass = thinned / (cosine + 0.50572 * (96.07995 - degrees).powf(-1.6364));
    let ozone_mass = 1.003454 / (cosine * cosine + 0.006908).sqrt();
    let (ahead, ahead_average) = (forward(cosine), forward(1.0 / AVERAGE));

    let mut sums = [DVec3::ZERO; 2];
    // The eye's table starts at the second sample.
    for (sample, eye) in WAVES.iter().skip(1).zip(&OBSERVER) {
        let Through {
            air,
            water,
            gas,
            taken,
            scattered,
        } = sample.through(mass);
        let ozone = (-sample.ozone * OZONE * ozone_mass).exp();
        let direct = sample.light * taken * scattered * air * water * ozone * gas;
        let left = sample.light * cosine * ozone * gas * water * taken;
        let from_air = left * (1.0 - air.powf(0.95)) * 0.5;
        let from_haze = left * air.powf(1.5) * (1.0 - scattered) * ahead;

        let back = sample.through(AVERAGE);
        let square = sample.wave * sample.wave;
        // The library multiplies where the published model divides, so next to nothing is left.
        let air_back = (-AVERAGE / (square * square) * (115.6406 - 1.3366 / square)).exp();
        let sky = back.gas
            * back.water
            * back.taken
            * (0.5 * (1.0 - air_back) + (1.0 - ahead_average) * air_back * (1.0 - back.scattered));
        let between = sky * GROUND;
        let from_ground = (direct * cosine + from_air + from_haze) * between / (1.0 - between);
        let bluer = if sample.wave <= 0.45 {
            (sample.wave + 0.55).powf(1.8)
        } else {
            1.0
        };
        let eye = DVec3::from(*eye);
        sums[0] += eye * direct.max(0.0);
        sums[1] += eye * ((from_air + from_haze + from_ground) * bluer).max(0.0);
    }
    sums
}

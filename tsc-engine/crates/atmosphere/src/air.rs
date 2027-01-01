//! What the sun, the moon and the sky shine with, and how bright it all looks.

use std::f64::consts::PI;

use glam::DVec3;

use crate::heavens::Heavens;
use crate::sky::{SkyTerms, Zenith};
use crate::spectrum;
use crate::tone::{self, Eye, LIGHTS, finished};

/// The height in metres over which the air thins to 1/e.
pub const SCALE_HEIGHT: f64 = 8435.0;

/// From the sky's own units to those of the lights.
const THOUSAND: f64 = 1000.0;
/// Lumens per watt over the sphere the library divides by, in thousands.
#[expect(clippy::approx_constant, reason = "the library's own value")]
const LUMENS: f64 = 683.0 / 3.14 * 0.001;

/// A closed deck of cloud overhead.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Overcast {
    /// How closed it is, 0 to 1.
    pub amount: f64,
    /// How much of the sky's and the sun's light gets through.
    pub ambient: f64,
    pub direct: f64,
}

/// Light from above, as XYZ.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct Shine {
    sun: DVec3,
    sun_scattered: DVec3,
    moon: DVec3,
    moon_scattered: DVec3,
}

/// The air and its light at one moment, for an eye at one height.
#[derive(Debug, Clone, PartialEq)]
pub struct Air {
    shine: Shine,
    /// The same as it reaches the clouds.
    shine_above: Shine,
    /// The night's own glow.
    glow: f64,
    eye: Eye,
    sky: SkyTerms,
    sun_up: f64,
}

/// The light of the evening sky, candela per square metre, by the sun's height from 5 degrees down.
const TWILIGHT: [f64; 22] = [
    2200.0, 1800.0, 1400.0, 1200.0, 710.0, 400.0, 190.0, 77.0, 28.0, 9.4, 2.9, 0.9, 0.3, 0.11,
    0.047, 0.021, 0.0092, 0.0031, 0.0022, 0.0019, 0.0018, 0.0018,
];

/// That light with the sun `height` degrees up.
fn twilight(height: f64) -> f64 {
    const SCALE: f64 = 0.1 / PI;
    let at = 5.0 - height;
    let value = |number: f64| {
        let known = number >= 0.0 && number < TWILIGHT.len() as f64;
        if known {
            TWILIGHT[number as usize]
        } else {
            0.0
        }
    };
    let (below, above) = (value(at.ceil()), value(at.floor()));
    (below + (above - below) * (at.ceil() - at)) * SCALE
}

/// The sun's direct and scattered light with it `height` degrees up.
fn sunshine(height: f64, thinned: f64) -> [DVec3; 2] {
    let day = spectrum::light((90.0 - height.max(1.0)).to_radians(), thinned);
    if height > 1.0 {
        return day;
    }
    let down = (-height / 2.0).clamp(0.0, 1.0).powi(2);
    let dusk = DVec3::new(1.0, 1.0, 2.0) * twilight(height);
    [day[0] * (1.0 - down), day[1] * (1.0 - down) + dusk * down]
}

/// How bright the moon is at `phase`, `distance` metres away and `height` degrees up.
fn moon_brightness(phase: f64, distance: f64, height: f64) -> f64 {
    const LEAST: f64 = 0.001;
    let dimmed = |angle: f64| {
        let half = angle / 2.0;
        1.0 - half.sin() * half.tan() * (1.0 / (angle / 4.0).tan()).ln()
    };
    let phase = phase.max(LEAST);
    let other = (PI - phase).rem_euclid(2.0 * PI).max(LEAST);
    let lit = 0.095 * dimmed(phase) + 1905.0 * dimmed(other);
    let light = lit * 4.350_227_918_4e11 / (3.0 * distance * distance) * LUMENS;
    light * (1.1247 * height.min(0.0)).exp()
}

impl Shine {
    fn new(heavens: &Heavens, thinned: f64, overcast: Overcast) -> Self {
        /// `moon-transmission-scale`.
        const MOON: f64 = 0.4;
        let height = |body: DVec3| body.y.clamp(-1.0, 1.0).asin().to_degrees();
        let [sun, sun_scattered] = sunshine(height(heavens.sun), thinned);
        let moon_height = height(heavens.moon);
        let brightness = moon_brightness(heavens.phase, heavens.moon_distance, moon_height);
        let [moon, moon_scattered] =
            spectrum::light((90.0 - moon_height).to_radians(), thinned).map(|l| l * brightness);
        let left = |through: f64| 1.0 + overcast.amount * (through - 1.0);
        Self {
            sun: sun * left(overcast.direct),
            sun_scattered: sun_scattered * left(overcast.ambient),
            moon: moon * MOON * left(overcast.direct),
            moon_scattered: moon_scattered * left(overcast.ambient),
        }
    }
}

impl Air {
    /// For an eye `height` metres up.
    pub fn new(heavens: &Heavens, height: f64, overcast: Overcast) -> Self {
        /// From this height on, clouds take the light at the ground.
        const HIGH: f64 = 1000.0;
        /// Starlight, airglow and the like, W/m².
        const NIGHT: f64 = 2e-6 + 1.2e-7 + 3e-8 + 5.1e-8 + 9.1e-9 + 9.1e-10;
        let thinned = (-height / SCALE_HEIGHT).exp();
        let shine = Shine::new(heavens, thinned, overcast);
        let shine_above = if height >= HIGH {
            Shine::new(heavens, 1.0, overcast)
        } else {
            shine
        };
        let glow = NIGHT * LUMENS * thinned;
        let eye = Eye::used_to(
            shine.sun_scattered + shine.moon_scattered + shine.moon + DVec3::Y * (THOUSAND * glow),
        );
        let sun = Zenith::new(
            shine.sun_scattered,
            (glow + shine.sun_scattered.y / THOUSAND) * thinned,
        );
        /// `moon-brightness-scale`.
        const MOON: f64 = 0.01;
        let moon = Zenith::new(
            shine.moon_scattered,
            shine.moon_scattered.y / THOUSAND * MOON * thinned,
        );
        Self {
            shine,
            shine_above,
            glow,
            eye,
            sky: SkyTerms::new(heavens, [sun, moon], thinned, overcast.amount, eye),
            sun_up: heavens.sun.y,
        }
    }

    /// The colour of sunlight, each channel at most 1.
    pub fn sun(&self) -> DVec3 {
        self.shown(self.shine.sun)
    }

    /// The colour of moonlight.
    pub fn moon(&self) -> DVec3 {
        self.shown(self.shine.moon * MOONLIGHT)
    }

    fn shown(&self, light: DVec3) -> DVec3 {
        finished(LIGHTS * self.eye.sees(light))
    }

    /// The light from all round, which is grey.
    pub fn ambient(&self) -> f64 {
        let sun = self.shine.sun_scattered + DVec3::Y * (THOUSAND * self.glow);
        let seen = self.eye.sees(sun).min(DVec3::ONE)
            + self
                .eye
                .sees(self.shine.moon_scattered * MOONLIGHT)
                .min(DVec3::ONE);
        finished(DVec3::splat((LIGHTS * seen.min(DVec3::ONE)).y)).y
    }

    /// The colour of the direct light on clouds, of the sun and the moon together.
    pub fn on_clouds(&self) -> DVec3 {
        let above = &self.shine_above;
        let seen = self.eye.sees(above.sun) + self.eye.sees(above.moon * MOONLIGHT);
        finished(LIGHTS * seen)
    }

    pub fn sky(&self) -> &SkyTerms {
        &self.sky
    }

    /// The colour of the sun's own disc, and how strong the glow round it is.
    pub fn disc(&self) -> (DVec3, f64) {
        /// `sun-glow-intensity`.
        const GLOW: f64 = 0.08;
        let colour = tone::within(LIGHTS * self.shine.sun);
        let colour = finished(colour.normalize_or_zero());
        (colour, (self.grey(self.shine.sun.y) * GLOW).clamp(0.0, 1.0))
    }

    /// The colour of the moon's disc.
    pub fn moon_disc(&self) -> DVec3 {
        /// `moon-brightness`, and how much of it is left by day.
        const BRIGHT: f64 = 2.0;
        const BY_DAY: f64 = 0.1;
        let low = -self.sun_up.clamp(-1.0, 1.0).asin().to_degrees();
        let dark = (low / 20.0).clamp(0.0, 1.0);
        let colour = finished(tone::within(LIGHTS * self.shine.moon));
        colour * BRIGHT * (BY_DAY + (1.0 - BY_DAY) * dark)
    }

    /// How bright white light of `light` looks.
    fn grey(&self, light: f64) -> f64 {
        let (x, y) = (0.312_73, 0.329_02);
        let white = DVec3::new(x / y, 1.0, (1.0 - x - y) / y) * light;
        self.eye.sees(white).y
    }

    /// Whether the sky is dark enough for stars.
    pub fn shows_stars(&self) -> bool {
        self.sky.sun.light < 0.01 && self.sky.overcast <= 0.0
    }
}

/// `moon-luminance-scale`.
const MOONLIGHT: f64 = 0.25;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::heavens::tests::{LONDON, at};

    /// A row of the spec's table: the month, day and hour; the sun's light, the moon's and the
    /// ambient; the sky overhead and at the horizon to the west and the east.
    type Row = (
        [f64; 3],
        [f64; 3],
        [f64; 3],
        f64,
        [f64; 3],
        [f64; 3],
        [f64; 3],
    );

    fn check(rows: &[Row], overcast: Overcast) {
        for &([month, day, hour], sun, moon, ambient, zenith, west, east) in rows {
            let heavens = Heavens::new(LONDON, &at(month as u32, day as u32, hour));
            let air = Air::new(&heavens, 0.0, overcast);
            let near = |what: &str, found: DVec3, wanted: [f64; 3]| {
                let ok = found.abs_diff_eq(DVec3::from(wanted), 6e-4);
                assert!(ok, "{month}-{day} {hour} {what}: {found} {wanted:?}");
            };
            near("sun", air.sun(), sun);
            near("moon", air.moon(), moon);
            near("ambient", DVec3::splat(air.ambient()), [ambient; 3]);
            near("zenith", air.sky().colour(DVec3::Y), zenith);
            near("west", air.sky().horizon(-PI / 2.0, 1.0), west);
            near("east", air.sky().horizon(PI / 2.0, 1.0), east);
        }
    }

    #[test]
    #[expect(clippy::approx_constant, reason = "a colour")]
    fn colours_are_those_of_the_game() {
        let dark = [0.0; 3];
        let rows = [
            (
                [6.0, 21.0, 0.0],
                dark,
                dark,
                0.0532,
                [0.0563, 0.0546, 0.0611],
                [0.0853, 0.0827, 0.0925],
                [0.0852, 0.0825, 0.0924],
            ),
            (
                [6.0, 21.0, 3.0],
                dark,
                dark,
                0.3365,
                [0.3379, 0.3273, 0.3665],
                [0.4995, 0.4838, 0.5415],
                [0.6002, 0.5812, 0.6505],
            ),
            (
                [6.0, 21.0, 3.5],
                dark,
                dark,
                0.4049,
                [0.3919, 0.3926, 0.4604],
                [0.6463, 0.6069, 0.6556],
                [0.8493, 0.7723, 0.8098],
            ),
            (
                [6.0, 21.0, 3.75],
                [1.0, 0.6311, 0.2186],
                dark,
                0.8755,
                [0.7637, 0.8474, 1.0],
                [1.0, 0.8893, 0.7129],
                [1.0, 0.8304, 0.5486],
            ),
            (
                [6.0, 21.0, 4.0],
                [1.0, 0.6755, 0.2774],
                dark,
                0.8826,
                [0.8704, 0.9279, 1.0],
                [1.0, 0.7174, 0.3415],
                [1.0, 0.7461, 0.3949],
            ),
            (
                [6.0, 21.0, 5.0],
                [1.0, 0.9257, 0.7424],
                dark,
                0.8816,
                [0.6357, 0.7817, 1.0],
                [1.0, 0.9718, 0.7644],
                [1.0, 0.9034, 0.6564],
            ),
            (
                [12.0, 5.0, 0.0],
                dark,
                [0.1754, 0.1865, 0.2005],
                0.1452,
                [0.0390, 0.0384, 0.0433],
                [0.0592, 0.0560, 0.0592],
                [0.0821, 0.0754, 0.0766],
            ),
            (
                [12.0, 5.0, 12.0],
                [1.0, 0.9777, 0.8661],
                dark,
                0.8816,
                [0.5848, 0.7391, 0.9799],
                [0.9551, 1.0, 0.8890],
                [0.9532, 1.0, 0.8906],
            ),
            (
                [12.0, 5.0, 16.0],
                [1.0, 0.6325, 0.2290],
                dark,
                0.7927,
                [0.7010, 0.7736, 0.9142],
                [1.0, 0.8286, 0.5391],
                [1.0, 0.8902, 0.7247],
            ),
        ];
        check(&rows, Overcast::default());
    }

    #[test]
    fn a_closed_deck_changes_the_sky_and_not_the_lights() {
        let overcast = Overcast {
            amount: 0.9,
            ambient: 0.18,
            direct: 0.09,
        };
        let rows = [
            (
                [6.0, 21.0, 12.0],
                [0.9673, 1.0, 0.9779],
                [0.004; 3],
                0.8774,
                [0.9191, 0.9041, 0.9779],
                [0.9274, 0.9070, 0.9475],
                [0.9276, 0.9072, 0.9477],
            ),
            (
                [6.0, 21.0, 4.0],
                [1.0, 0.6777, 0.2909],
                [0.0; 3],
                0.7955,
                [0.9679, 0.9455, 1.0],
                [1.0, 0.9254, 0.9375],
                [1.0, 0.9318, 0.9452],
            ),
        ];
        check(&rows, overcast);
    }

    #[test]
    fn stars_show_at_night_only() {
        let air = |hour| {
            let heavens = Heavens::new(LONDON, &at(12, 5, hour));
            Air::new(&heavens, 0.0, Overcast::default())
        };
        assert!(air(0.0).shows_stars());
        assert!(!air(12.0).shows_stars());
        let (night, day) = (air(0.0).moon_disc(), air(12.0).disc().0);
        assert!(night.x > 0.5 && day.x > 0.5, "{night} {day}");
    }
}

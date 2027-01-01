//! How bright each part of the sky is, and its colour.

use std::f64::consts::FRAC_PI_2;

use glam::{DVec2, DVec3};

use crate::heavens::Heavens;
use crate::hosek::Shape;
use crate::spectrum::TURBIDITY;
use crate::tone::{self, Eye, finished};

/// The sky straight up, as far as one body lights it.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Zenith {
    /// Chromaticity.
    pub colour: DVec2,
    /// Kilocandela per square metre.
    pub light: f64,
}

impl Zenith {
    pub(crate) fn new(scattered: DVec3, light: f64) -> Self {
        let sum = scattered.element_sum();
        let colour = if sum > 0.0 {
            DVec2::new(scattered.x, scattered.y) / sum
        } else {
            DVec2::splat(0.2)
        };
        Self { colour, light }
    }
}

/// Everything the sky's colour in a direction is made from. [`SkyTerms::colour`] shows how; the
/// renderer's shader does the same.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct SkyTerms {
    /// Towards the bodies.
    pub to_sun: DVec3,
    pub to_moon: DVec3,
    pub sun: Zenith,
    pub moon: Zenith,
    /// The shape of the sky by Perez, for x, y and the light: A to E each.
    pub perez: [[f64; 5]; 3],
    /// One over that shape's value straight up, for the sun and the moon.
    pub sun_scale: DVec3,
    pub moon_scale: DVec3,
    /// The shape of the sky by Hosek and Wilkie, for X, Y and Z, and the brightness of each.
    pub hosek: [[f64; 9]; 3],
    pub radiances: DVec3,
    /// How far the sun's sky is that of Perez: with the sun low or down.
    pub low: f64,
    /// What is left of the air above, which dims Hosek's sky.
    pub thinned: f64,
    /// How closed the clouds are.
    pub overcast: f64,
    /// What the eye makes of XYZ and of what rods see.
    pub day: f64,
    pub night: DVec3,
}

/// Preetham's shape for the air's haze.
fn perez_shape() -> [[f64; 5]; 3] {
    const T: f64 = TURBIDITY;
    [
        [
            -0.0193 * T - 0.2592,
            -0.0665 * T + 0.0008,
            -0.0004 * T + 0.2125,
            -0.0641 * T - 0.8989,
            -0.0033 * T + 0.0452,
        ],
        [
            -0.0167 * T - 0.2608,
            -0.0950 * T + 0.0092,
            -0.0079 * T + 0.2102,
            -0.0441 * T - 1.6537,
            -0.0109 * T + 0.0529,
        ],
        [
            0.1787 * T - 1.4630,
            -0.3554 * T + 0.4275,
            -0.0227 * T + 5.3251,
            0.1206 * T - 2.5771,
            -0.0670 * T + 0.3703,
        ],
    ]
}

/// The shape's value at `up`, the cosine from straight up, and `angle` from the body.
fn perez([a, b, c, d, e]: [f64; 5], up: f64, angle: f64) -> f64 {
    (1.0 + a * (b / up).exp()) * (1.0 + c * (d * angle).exp() + e * angle.cos().powi(2))
}

impl SkyTerms {
    pub(crate) fn new(
        heavens: &Heavens,
        [sun, moon]: [Zenith; 2],
        thinned: f64,
        overcast: f64,
        eye: Eye,
    ) -> Self {
        let shape = perez_shape();
        let height = |body: DVec3| body.y.clamp(-1.0, 1.0).asin();
        let scale = |body: DVec3| {
            let angle = FRAC_PI_2 - height(body);
            DVec3::from(shape.map(|shape| 1.0 / perez(shape, 1.0, angle)))
        };
        let Shape {
            coefficients,
            radiances,
        } = Shape::new(height(heavens.sun));
        Self {
            to_sun: heavens.sun,
            to_moon: heavens.moon,
            sun,
            moon,
            perez: shape,
            sun_scale: scale(heavens.sun),
            moon_scale: scale(heavens.moon),
            hosek: coefficients,
            radiances,
            low: (1.0 - height(heavens.sun).to_degrees()).clamp(0.0, 1.0),
            thinned,
            overcast,
            day: eye.day,
            night: eye.night,
        }
    }

    /// The light from `towards`, a unit vector, as XYZ.
    fn light(&self, towards: DVec3) -> DVec3 {
        let up = towards.y;
        let angle = |body: DVec3| towards.dot(body).clamp(-1.0, 1.0).acos();
        let (from_sun, from_moon) = (angle(self.to_sun), angle(self.to_moon));
        let shaped = |angle: f64, scale: DVec3, zenith: Zenith| {
            let shape = DVec3::from(self.perez.map(|shape| perez(shape, up, angle)));
            shape * scale * zenith.colour.extend(zenith.light)
        };
        let whole = Shape {
            coefficients: self.hosek,
            radiances: self.radiances,
        }
        .light(up, from_sun);
        let sum = whole.element_sum();
        let high = DVec3::new(whole.x / sum, whole.y / sum, whole.y * self.thinned);
        let sun = high.lerp(shaped(from_sun, self.sun_scale, self.sun), self.low);
        let moon = shaped(from_moon, self.moon_scale, self.moon);
        // The even light under clouds; for the moon the library puts the brackets wrongly.
        let under = |sky: DVec3, zenith: Zenith, share: f64| {
            sky.lerp(DVec3::new(0.31, 0.316, zenith.light * share), self.overcast)
        };
        let sun = under(sun, self.sun, (1.0 + 2.0 * up) / 3.0);
        let moon = under(moon, self.moon, 1.0 + 2.0 / 3.0 * up);
        [sun, moon]
            .into_iter()
            .filter(|sky| sky.y > 0.0)
            .map(|sky| DVec3::new(sky.x, sky.y, 1.0 - sky.x - sky.y) * (sky.z / sky.y * 1000.0))
            .sum()
    }

    fn shown(&self, light: DVec3) -> DVec3 {
        let eye = Eye {
            day: self.day,
            night: self.night,
        };
        finished(tone::SKY * eye.sees(light))
    }

    /// The colour of the sky towards a unit vector. Below the horizon it is that of the horizon.
    pub fn colour(&self, towards: DVec3) -> DVec3 {
        self.shown(self.light(DVec3::new(towards.x, towards.y.max(0.01), towards.z)))
    }

    /// The colour of haze: that of the horizon, averaged across a view `width` radians wide that
    /// looks `heading` radians from north to the east.
    pub fn horizon(&self, heading: f64, width: f64) -> DVec3 {
        /// How high it is taken, radians.
        const HEIGHT: f64 = 0.0008;
        const DIRECTIONS: u32 = 8;
        let sum: DVec3 = (0..DIRECTIONS)
            .map(|number| {
                let along = f64::from(number) / f64::from(DIRECTIONS - 1) - 0.5;
                let (sine, cosine) = (heading + along * width).sin_cos();
                let level = HEIGHT.cos();
                self.light(DVec3::new(sine * level, HEIGHT.sin(), cosine * level))
            })
            .sum();
        self.shown(sum / f64::from(DIRECTIONS))
    }
}

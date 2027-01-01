//! From light to what a picture shows: an eye that gets used to the dark (Durand and Dorsey, after
//! Ferwerda), and the screen's colours.

use glam::{DMat3, DVec3};

/// The brightest the picture shows, and the library's `brightness`.
const WHITE: f64 = 100.0;
const BRIGHTNESS: f64 = 0.7;
/// What colour rods see, blueish.
const ROD_COLOUR: DVec3 = DVec3::new(0.3, 0.3, 0.4);
/// How much rods see of X, Y and Z.
const RODS: DVec3 = DVec3::new(-0.702, 1.039, 0.433);

/// From XYZ to the screen's red, green and blue: for lights.
pub(crate) const LIGHTS: DMat3 = DMat3::from_cols_array(&[
    2.370_67,
    -0.513_885,
    0.005_298_18, //
    -0.900_04,
    1.425_3,
    -0.014_694_9, //
    -0.470_634,
    0.088_581_4,
    1.009_4,
]);
/// The same for the sky.
pub(crate) const SKY: DMat3 = DMat3::from_cols_array(&[
    3.240_479, -0.969_256, 0.055_648, //
    -1.537_15, 1.875_992, -0.204_043, //
    -0.498_535, 0.041_556, 1.057_311,
]);

/// The least difference in light the eye sees by day.
fn day_threshold(light: f64) -> f64 {
    let log = light.ln();
    if light <= 0.0 || log <= -2.6 {
        (-0.72_f64).exp()
    } else if log >= 1.9 {
        (log - 1.255).exp()
    } else {
        ((0.249 * log + 0.65).powf(2.7) - 0.72).exp()
    }
}

/// And by night.
fn night_threshold(light: f64) -> f64 {
    let log = light.ln();
    if light <= 0.0 || log <= -3.94 {
        (-2.86_f64).exp()
    } else if log >= -1.44 {
        (log - 0.395).exp()
    } else {
        ((0.405 * log + 1.6).powf(2.18) - 2.86).exp()
    }
}

/// An eye used to some light.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) struct Eye {
    /// What XYZ is multiplied by, and what the rods' light is.
    pub day: f64,
    pub night: DVec3,
}

impl Eye {
    /// Used to `light`, as XYZ.
    pub fn used_to(light: DVec3) -> Self {
        let rods = light.dot(RODS).max(0.0) / BRIGHTNESS;
        let cones = light.y.max(0.0) / BRIGHTNESS;
        let shown = day_threshold(WHITE);
        let dark = ((WHITE - 0.25 * rods) / (WHITE + rods)).max(0.0);
        Self {
            day: (1.0 - dark) * shown / day_threshold(cones) / WHITE,
            night: ROD_COLOUR * (dark * shown / night_threshold(rods) / WHITE),
        }
    }

    pub fn sees(&self, light: DVec3) -> DVec3 {
        self.night * light.dot(RODS).max(0.0) + light * self.day
    }
}

/// A colour a screen can show, in its own scale: no channel below 0 or above 1.
pub(crate) fn finished(colour: DVec3) -> DVec3 {
    within(colour).powf(1.0 / 2.4)
}

/// `colour` with no channel below 0 or above 1, keeping its hue.
pub(crate) fn within(colour: DVec3) -> DVec3 {
    let colour = colour - colour.min_element().min(0.0);
    colour / colour.max_element().max(1.0)
}

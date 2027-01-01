//! The light and air around everything.

use glam::Vec3;

use crate::sky::Sky;

/// A light that comes from one direction everywhere.
#[derive(Debug, Clone, Copy)]
pub struct Light {
    /// Towards where it comes from.
    pub towards: Vec3,
    pub colour: [f32; 3],
}

/// The light and air around everything.
#[derive(Debug, Clone, Copy)]
pub struct Environment {
    /// The sun or the moon.
    pub light: Light,
    pub ambient: [f32; 3],
    /// `None` for the game's "Deferred Mode". Without it, models are also lit by these two, a
    /// back fill and a light from below, and no lamps light anything.
    pub fill: Option<[Light; 2]>,
    /// What shows where nothing is drawn.
    pub background: [f32; 3],
    pub fog_colour: [f32; 3],
    /// Of exponential fog, per metre; 0 for none.
    pub fog_density: f32,
    /// Metres ahead where it begins and where it hides everything, for the smoke without deferred
    /// mode, which is fogged evenly between them.
    pub fog_range: [f32; 2],
    /// Whether it is night: models switch their `night` and `_day` parts with it.
    pub night: bool,
    /// What shows of the sky, once [`Renderer::set_sky_model`] has given it a shape.
    pub sky: Option<Sky>,
}

impl Default for Environment {
    /// A clear midday, for looking at models.
    fn default() -> Self {
        Self {
            light: Light {
                towards: Vec3::new(0.45, 0.7, 0.55),
                colour: [0.75, 0.72, 0.66],
            },
            ambient: [0.42, 0.44, 0.48],
            fill: None,
            background: [0.62, 0.72, 0.82],
            fog_colour: [0.0; 3],
            fog_density: 0.0,
            fog_range: [f32::MAX / 2.0, f32::MAX],
            night: false,
            sky: None,
        }
    }
}

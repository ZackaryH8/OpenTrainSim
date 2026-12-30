//! Turning the weather's precipitation into what the renderer draws.
//!
//! A legacy (`RW_…`) weather says how its particles look. A SilverLining weather leaves that to
//! the library, whose numbers here are those of `data/SilverLining/SilverLining.config`.

use assets::Library;
use environment::Conditions;
use glam::{DVec3, Vec3};
use render::{Precipitation, Renderer, Shape};
use world::{PRECIPITATION_HAIL, PRECIPITATION_SLEET, PRECIPITATION_SNOW};

/// ASSUMPTION(Q130): how fast the library's rain, sleet and snow fall, metres a second. A legacy
/// weather gives its own `PrecipitationSpeed`; SilverLining's is always 1.
const FALL: [f32; 3] = [9.0, 6.0, 1.0];

/// ASSUMPTION(Q130): half the side of the box of legacy particles, metres, and how many it holds at
/// density 1: of pictures over a metre wide (sheets of drops) and of small ones. The spec has
/// neither.
const LEGACY_HALF_BOX: f32 = 20.0;
const LEGACY_SHEETS: f32 = 600.0;
const LEGACY_SMALL: f32 = 30_000.0;

/// Where the particles have got to, and the picture the renderer was last given.
#[derive(Debug, Default)]
pub(super) struct Falling {
    drift: DVec3,
    picture: Option<String>,
    loaded: bool,
}

/// Metres a second that the particles move: `fall` down, and with the wind.
///
/// ASSUMPTION(Q130): the particles go the way the sky's cloud layers turn (`CloudDrift`), and
/// `WindSpeed` is in metres a second.
fn velocity(conditions: &Conditions) -> Vec3 {
    let fall = if conditions.look.is_some() {
        conditions.precipitation_speed
    } else {
        match conditions.precipitation_type {
            PRECIPITATION_SNOW => FALL[2],
            PRECIPITATION_SLEET => FALL[1],
            _ => FALL[0],
        }
    };
    let (sine, cosine) = conditions.wind_direction.sin_cos();
    Vec3::new(
        sine * conditions.wind_speed,
        -fall,
        -cosine * conditions.wind_speed,
    )
}

/// What falls in `conditions`, not yet moved. `None` if nothing does.
fn particles(conditions: &Conditions) -> Option<Precipitation> {
    let density = conditions.precipitation_density.clamp(0.0, 1.0);
    let velocity = velocity(conditions);
    let speed = velocity.length();
    let base = Precipitation {
        heading: velocity.normalize_or(Vec3::NEG_Y),
        ..Default::default()
    };
    let found = match conditions.look {
        Some(look) => {
            let [width, height] = look.size;
            let number = if width > 1.0 {
                LEGACY_SHEETS
            } else {
                LEGACY_SMALL
            };
            if width <= 0.0 || height <= 0.0 {
                return None;
            }
            Precipitation {
                shape: Shape::Picture,
                count: (density * number).round() as u32,
                half_box: LEGACY_HALF_BOX,
                // ASSUMPTION(Q130): the streak multiplier stretches the quad upwards.
                size: [width, height * look.streak.max(1.0)],
                uv: look.uv,
                alpha: look.alpha,
                ..base
            }
        }
        // `rain-volume-radius`, `snow-volume-radius`, the `…-max-particles`, the streak times and
        // width multipliers, `sleet-alpha` and `…-minimum-pixels`.
        // ASSUMPTION(Q130): drops of 2 mm, flakes of 2 mm times `snowflake-size-multiplier`, and the
        // alphas of rain and snow.
        None => match conditions.precipitation_type {
            PRECIPITATION_SNOW => Precipitation {
                shape: Shape::Flake,
                count: (density * 100_000.0).round() as u32,
                half_box: 20.0,
                size: [0.03; 2],
                alpha: [0.8; 2],
                min_pixels: 2.5,
                ..base
            },
            PRECIPITATION_SLEET | PRECIPITATION_HAIL => Precipitation {
                shape: Shape::Streak,
                count: (density * 50_000.0).round() as u32,
                half_box: 10.0,
                size: [0.004, speed * 0.01],
                alpha: [0.6; 2],
                min_pixels: 5.0,
                ..base
            },
            _ => Precipitation {
                shape: Shape::Streak,
                count: (density * 30_000.0).round() as u32,
                half_box: 10.0,
                size: [0.006, speed / 60.0],
                alpha: [0.8; 2],
                min_pixels: 5.0,
                ..base
            },
        },
    };
    (found.count > 0).then_some(found)
}

impl Falling {
    /// Lets the particles fall and blow for `seconds`.
    pub fn advance(&mut self, seconds: f32, conditions: &Conditions) {
        self.drift += velocity(conditions).as_dvec3() * f64::from(seconds);
    }

    /// What the renderer draws of `conditions`.
    pub fn now(&self, conditions: &Conditions) -> Option<Precipitation> {
        particles(conditions).map(|found| Precipitation {
            drift: self.drift,
            ..found
        })
    }

    /// Gives the renderer the picture named `texture`, a legacy weather's `TextureID`, if it has
    /// not got it. Without one the renderer draws a blank, so nothing is named for that.
    pub fn prepare(&mut self, library: &Library, renderer: &mut Renderer, texture: &str) {
        if self.picture.as_deref() == Some(texture) {
            return;
        }
        let read = (!texture.is_empty())
            .then(|| library.find_texture("", texture))
            .flatten()
            .and_then(|path| assets::read_file(path).ok())
            .and_then(|bytes| assets::read_texture(&bytes).ok());
        if read.is_none() && !texture.is_empty() {
            eprintln!("precipitation picture not read: {texture}");
        }
        renderer.set_precipitation_picture(read.as_ref());
        self.picture = Some(texture.to_owned());
        self.loaded = read.is_some();
    }

    /// Whether the picture last asked for could be had.
    pub fn has_picture(&self) -> bool {
        self.loaded
    }
}

#[cfg(test)]
mod tests {
    use environment::Look;

    use super::*;

    fn weather(kind: i32, density: f32) -> Conditions {
        Conditions {
            precipitation_type: kind,
            precipitation_density: density,
            precipitation_speed: 1.0,
            ..Default::default()
        }
    }

    #[test]
    fn density_gives_the_number() {
        let count = |kind, density| particles(&weather(kind, density)).map(|found| found.count);
        assert_eq!(count(0, 0.0), None);
        assert_eq!(count(0, 0.5), Some(15_000));
        assert_eq!(count(PRECIPITATION_SNOW, 0.5), Some(50_000));
    }

    #[test]
    fn a_legacy_look_without_a_size_draws_nothing() {
        let mut conditions = weather(0, 1.0);
        conditions.look = Some(Look::default());
        assert_eq!(particles(&conditions), None);
        conditions.look = Some(Look {
            size: [3.8, 3.8],
            streak: 3.0,
            ..Default::default()
        });
        let found = particles(&conditions).unwrap();
        assert_eq!((found.count, found.size), (600, [3.8, 3.8 * 3.0]));
    }

    #[test]
    fn a_change_of_wind_moves_nothing_at_once() {
        let mut falling = Falling::default();
        let mut conditions = weather(PRECIPITATION_SNOW, 1.0);
        falling.advance(100.0, &conditions);
        let before = falling.drift;
        assert_eq!(before, DVec3::new(0.0, -100.0, 0.0));
        conditions.wind_speed = 10.0;
        falling.advance(0.0, &conditions);
        assert_eq!(falling.drift, before);
        falling.advance(1.0, &conditions);
        assert_eq!(falling.drift - before, DVec3::new(0.0, -1.0, -10.0));
    }
}

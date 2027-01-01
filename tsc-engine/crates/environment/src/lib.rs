//! What the sky and the weather are like at a time of day.
//!
//! Spec: `tsc-spec/specs/environment.md`; rule numbers below are from there.

mod drift;
mod layers;
mod library;
mod lighting;
mod look;
mod stand_in;
mod weather;
pub mod windscreen;

pub use drift::{CloudDrift, TurnRate};
pub use layers::{CloudTravel, SeenLayer, overcast};
pub use library::{LibrarySky, time_zone};
pub use look::Look;
pub use stand_in::stand_in_weather;
pub use weather::Falls;

pub use lighting::{Levels, Light, Lighting, colours_at, is_night, light, sky_fog};
pub use weather::{Conditions, WeatherController};

/// Seconds in a day.
const DAY: f32 = 86400.0;

fn mix(from: f32, to: f32, weight: f32) -> f32 {
    from + (to - from) * weight
}

fn mix3(from: [f32; 3], to: [f32; 3], weight: f32) -> [f32; 3] {
    std::array::from_fn(|i| mix(from[i], to[i], weight))
}

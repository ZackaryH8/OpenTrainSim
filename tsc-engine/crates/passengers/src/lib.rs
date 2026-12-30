//! The people on platforms: where they come from, wait and walk, and how they get on and off
//! trains (spec: `passengers.md`). It draws nothing.
//!
//! Places are in metres east (X) and north (Y) of the start of the platform's loft.

mod ground;
mod person;
mod platform;
mod random;
mod steering;

pub use ground::{Ground, LinePoint, Obstacle};
pub use person::{Character, Clip, Person, Playing, State};
pub use platform::{Conditions, Door, Platform, Setup};

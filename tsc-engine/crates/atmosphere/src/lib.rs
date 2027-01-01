//! The sky as the game's SilverLining library works it out: where the sun, moon and stars are, how
//! bright they and the sky look, and the clouds (spec: `tsc-spec/specs/silverlining-sky.md` and
//! `silverlining-clouds.md`).
//!
//! Directions are x east, y up, z north.

mod air;
mod cumulus;
mod heavens;
mod hosek;
mod random;
mod sky;
mod spectrum;
mod tables;
mod tone;

pub use air::{Air, Overcast, SCALE_HEIGHT};
pub use cumulus::{Cloud, Habit, Heap, Piece, clouds};
pub use heavens::{Heavens, Moment, Place, Planet};
pub use random::Random;
pub use sky::SkyTerms;

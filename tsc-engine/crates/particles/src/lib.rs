//! Smoke, steam and dust: particles that emitters let out and the wind carries off
//! (spec: `particles.md`). Nothing here draws or needs a window.
//!
//! This file holds what all emitters share: the quality, the wind and the order they are worked in.
//! `emitter` is one of them, and `sprite` what is to be drawn of it.

use glam::{DVec3, Mat3, Vec3};

mod emitter;
mod random;
mod sprite;
#[cfg(test)]
mod tests;

pub use emitter::{Control, Emitter};
pub use random::Dice;
pub use sprite::Sprite;

/// The game's `DetailParticles`: how many particles there are and how far away.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Quality {
    Low,
    Medium,
    #[default]
    High,
}

impl Quality {
    /// What the settings page calls them.
    pub const LEVELS: [&str; 3] = ["Low", "Medium", "High"];

    /// By the number of the game's setting.
    pub fn of_level(level: usize) -> Option<Self> {
        [Self::Low, Self::Medium, Self::High].get(level).copied()
    }

    pub fn level(self) -> usize {
        self as usize
    }

    /// Metres from the camera beyond which there is nothing.
    pub fn reach(self) -> f32 {
        [400.0, 800.0, 1000.0][self.level()]
    }

    /// What of a number in a blueprint is left.
    fn share(self, number: i32) -> i32 {
        number / [3, 2, 1][self.level()]
    }

    /// How much of a release `away` metres off starts. Below 0 the emitter stands still.
    fn released(self, away: f32) -> f32 {
        (self.reach() - away) * [0.005, 0.0025, 0.002][self.level()]
    }

    /// How solid particles are that far off; 0 or less for nothing.
    fn solid(self, away: f32) -> f32 {
        ((self.reach() - away) * [0.01, 0.005, 0.005][self.level()]).min(1.0)
    }
}

/// The wind, and how long the drive has gone on for its gusts.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Air {
    /// Metres per second.
    pub speed: f32,
    /// Radians from north to where it blows, east being a quarter turn.
    pub direction: f32,
    pub seconds: f64,
}

impl Air {
    /// The wind at a moment: every emitter has its own, some moments apart.
    fn gust(&self, after: f64) -> Vec3 {
        let t = self.seconds + after;
        let wave = |size: f64, pace: f64| (size * (pace * t).sin()) as f32;
        let speed = self.speed
            + wave(0.6432, 0.03265)
            + wave(0.342, 5.981)
            + wave(0.0742, 10.3219)
            + wave(0.4742, 1.7543);
        let direction = self.direction + wave(0.1, 0.8765) + wave(0.026, 7.987);
        Vec3::new(direction.sin(), 0.0, direction.cos()) * speed
    }
}

/// An emitter and where it is now.
pub struct Seat<'a> {
    pub emitter: &'a mut Emitter,
    /// What scripts and the engine have set, in which it also notes that it has stopped.
    pub control: &'a mut Control,
    pub place: DVec3,
    /// From its own axes to the world's.
    pub axes: Mat3,
    /// Of what it is fixed to, metres per second.
    pub velocity: Vec3,
}

/// Lets `seconds` pass for all emitters, with the camera at `eye`.
pub fn step(
    seats: &mut [Seat],
    air: &Air,
    seconds: f32,
    eye: DVec3,
    quality: Quality,
    dice: &mut Dice,
) {
    /// Seconds between the winds of two emitters.
    const APART: f64 = 0.06543;
    // In the order they were last drawn.
    seats.sort_by(|a, b| b.emitter.away().total_cmp(&a.emitter.away()));
    let mut after = 0.0;
    for seat in seats {
        after += APART;
        seat.emitter.prepare(quality);
        seat.step(air.gust(after), seconds, eye, quality, dice);
    }
}

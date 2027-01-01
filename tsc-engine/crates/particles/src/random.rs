//! Random numbers, the same each time for the same seed.

use std::f32::consts::PI;

use glam::Vec3;

/// Gives numbers as the C library of the original does: whole ones up to 32767.
#[derive(Debug, Clone)]
pub struct Dice(u32);

impl Dice {
    pub fn new(seed: u32) -> Self {
        Self(seed)
    }

    pub(crate) fn roll(&mut self) -> i32 {
        self.0 = self.0.wrapping_mul(0x343FD).wrapping_add(0x26_9EC3);
        ((self.0 >> 16) & 0x7fff) as i32
    }

    /// Anything from `-most` to `most`.
    pub(crate) fn within(&mut self, most: f32) -> f32 {
        (self.roll() as f32 / 32767.0 * 2.0 - 1.0) * most
    }

    /// A whole number of metres off the middle of `across`.
    pub(crate) fn place(&mut self, across: f32) -> f32 {
        let count = across as i32;
        if count <= 0 {
            return 0.0;
        }
        (self.roll() % count - count / 2) as f32
    }

    /// Of length 1, every way being as likely.
    pub(crate) fn direction(&mut self) -> Vec3 {
        let up = self.within(1.0);
        let (sine, cosine) = self.within(PI).sin_cos();
        let out = (1.0 - up * up).max(0.0).sqrt();
        Vec3::new(out * cosine, up, out * sine)
    }
}

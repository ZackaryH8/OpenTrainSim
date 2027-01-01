//! The random numbers of Microsoft's C library, which the original plants with.

/// The sequence that begins at a seed.
pub(crate) struct Random(u32);

impl Random {
    pub fn new(seed: u32) -> Self {
        Self(seed)
    }

    /// 0 to 32767.
    fn step(&mut self) -> u32 {
        self.0 = self.0.wrapping_mul(214_013).wrapping_add(2_531_011);
        self.0 >> 16 & 0x7fff
    }

    /// 0 to 1, both included.
    pub fn next(&mut self) -> f32 {
        self.step() as f32 / 32767.0
    }

    /// 0 to 255.
    pub fn byte(&mut self) -> u8 {
        (self.step() & 255) as u8
    }

    /// An angle from 0 to half a turn, in radians.
    pub fn half_turn(&mut self) -> f32 {
        self.step() as f32 / 65_535.0 * std::f32::consts::TAU
    }

    /// One of 0 to 3.
    pub fn quarter(&mut self) -> u8 {
        (self.step() & 3) as u8
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sequence_is_that_of_the_c_library() {
        // What `rand()` gives after `srand(1)`.
        let mut random = Random::new(1);
        let first: Vec<_> = (0..5).map(|_| random.step()).collect();
        assert_eq!(first, [41, 18467, 6334, 26500, 19169]);
    }
}

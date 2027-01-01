//! The library's random numbers, which give the same clouds every time.

/// A source of random numbers, always starting from the same point.
#[derive(Debug, Clone, Default)]
pub struct Random(u32);

impl Random {
    fn next(&mut self) -> u32 {
        self.0 = self.0.wrapping_mul(1_103_515_245).wrapping_add(12_345) & 0x7FFF_FFFF;
        self.0
    }

    /// The next number, from 0 to 1.
    pub fn fraction(&mut self) -> f64 {
        f64::from(self.next()) / 2_147_483_647.0
    }

    /// The next whole number from 0 to `last`, both included.
    pub fn up_to(&mut self, last: u32) -> u32 {
        self.next() % (last + 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_numbers_are_the_library_s() {
        let mut random = Random::default();
        assert!((random.fraction() - 5.7486e-6).abs() < 1e-9);
        assert!((random.fraction() - 0.655_154).abs() < 1e-6);
    }
}

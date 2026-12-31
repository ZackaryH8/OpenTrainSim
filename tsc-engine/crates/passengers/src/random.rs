//! Random numbers, the same each time for the same seed.

#[derive(Debug, Clone)]
pub(crate) struct Random(u32);

impl Random {
    pub fn new(seed: u32) -> Self {
        Self(seed)
    }

    /// From 0 up to but not including 1.
    pub fn part(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(0x343FD).wrapping_add(0x26_9EC3);
        ((self.0 >> 16) & 0x7fff) as f32 / 32768.0
    }

    /// From 0 up to but not including `count`. 0 if there are none.
    pub fn below(&mut self, count: usize) -> usize {
        (self.part() * count as f32) as usize
    }

    /// The mean of several numbers below `count`, which lies near the middle more often.
    pub fn middling(&mut self, count: usize, of: usize) -> usize {
        (0..of).map(|_| self.below(count)).sum::<usize>() / of.max(1)
    }
}

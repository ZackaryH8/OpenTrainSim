//! Keeps what a route has on the GPU within what the GPU has room for. Only what is drawn changes:
//! the simulation goes on alike.

/// Frames between two looks at how much is used.
pub const EVERY: u32 = 120;
/// Looks in a row with room to spare before more is loaded again: about a minute.
const SPARE_LOOKS: u32 = 30;

/// What is given up at each level, one after the other.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Level {
    /// Vehicle models go as soon as they are out of sight, not a while later.
    pub tight: bool,
    /// Of how far there is to see.
    pub distance: f64,
    /// The most pixels along a side of a texture loaded from now on.
    pub largest_texture: u32,
}

const LEVELS: [Level; 5] = [
    level(false, 1.0, u32::MAX),
    level(true, 1.0, 1024),
    level(true, 0.75, 1024),
    level(true, 0.5, 512),
    level(true, 0.3, 256),
];

const fn level(tight: bool, distance: f64, largest_texture: u32) -> Level {
    Level {
        tight,
        distance,
        largest_texture,
    }
}

/// How much may be used, and how much is given up for that.
#[derive(Debug, Clone, Default)]
pub struct Budget {
    /// Bytes. `None` until the GPU was full, unless the player set it.
    limit: Option<u64>,
    level: usize,
    spare: u32,
}

impl Budget {
    pub fn new(limit: Option<u64>) -> Self {
        Self {
            limit,
            ..Self::default()
        }
    }

    pub fn level(&self) -> Level {
        LEVELS[self.level]
    }

    /// Takes in how much is used, and whether that fills the GPU. Returns whether the level changed.
    pub fn look(&mut self, used: u64, full: bool) -> bool {
        if full {
            // Something else may have the rest of the GPU, so the most that fits is learned.
            let fits = used / 10 * 9;
            self.limit = Some(self.limit.map_or(fits, |limit| limit.min(fits)));
        }
        let Some(limit) = self.limit else {
            return false;
        };
        let before = self.level;
        if full || used > limit {
            self.spare = 0;
            self.level = (self.level + 1).min(LEVELS.len() - 1);
        } else if used < limit / 10 * 6 {
            self.spare += 1;
            if self.spare >= SPARE_LOOKS {
                self.spare = 0;
                self.level = self.level.saturating_sub(1);
            }
        } else {
            self.spare = 0;
        }
        self.level != before
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_is_given_up_while_all_fits() {
        let mut budget = Budget::default();
        assert!(!budget.look(u64::MAX, false));
        assert_eq!(budget.level(), LEVELS[0]);
        assert_eq!(budget.level().distance, 1.0);
    }

    #[test]
    fn what_fills_the_gpu_is_learned() {
        let mut budget = Budget::default();
        assert!(budget.look(1000, true));
        assert_eq!((budget.limit, budget.level), (Some(900), 1));
        // In between, it stays as it is.
        assert!(!budget.look(800, false));
        assert!(budget.look(901, false));
        assert_eq!(budget.level, 2);
        // The last level stays, however much is used.
        for _ in 0..10 {
            budget.look(2000, false);
        }
        assert_eq!(budget.level(), LEVELS[4]);
    }

    #[test]
    fn more_is_loaded_again_only_after_a_while() {
        let mut budget = Budget::new(Some(1000));
        budget.look(1001, false);
        for _ in 1..SPARE_LOOKS {
            assert!(!budget.look(500, false));
        }
        // A full moment starts the wait again.
        assert!(!budget.look(700, false));
        for _ in 1..SPARE_LOOKS {
            assert!(!budget.look(500, false));
        }
        assert!(budget.look(500, false));
        assert_eq!(budget.level, 0);
    }
}

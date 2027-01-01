//! Keeps what a route has on the GPU within what the GPU has room for. Only what is drawn changes:
//! the simulation goes on alike.

use std::time::{Duration, Instant};

/// The longest between two looks at how full the GPU is. Other programs can fill it too.
const EVERY: Duration = Duration::from_secs(2);
/// Bytes more than at the last look that make the next one due at once. Well below what
/// [`gpu_memory::Reading::is_nearly_full`] keeps free, so that loading does not run past it.
const GROWTH: u64 = 32 << 20;
/// How long there has to be room to spare before more is loaded again.
const SPARE: Duration = Duration::from_secs(60);

/// When to look at how full the GPU is.
#[derive(Debug, Clone)]
pub struct Looks {
    start: Instant,
    /// When the last one was, since the start, and the bytes used then.
    last: Option<(Duration, u64)>,
}

impl Default for Looks {
    fn default() -> Self {
        Self {
            start: Instant::now(),
            last: None,
        }
    }
}

impl Looks {
    /// Whether it is time for one, with so many bytes used.
    pub fn is_due(&self, used: u64) -> bool {
        self.is_due_at(self.start.elapsed(), used)
    }

    fn is_due_at(&self, now: Duration, used: u64) -> bool {
        self.last
            .is_none_or(|(at, before)| now >= at + EVERY || used >= before.saturating_add(GROWTH))
    }

    /// Notes that one is taken. Returns the time since the start.
    pub fn look(&mut self, used: u64) -> Duration {
        let now = self.start.elapsed();
        self.last = Some((now, used));
        now
    }
}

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
    /// Since when there has been room to spare.
    spare: Option<Duration>,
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

    /// Takes in how much is used at the time `now`, and whether that fills the GPU. Returns whether
    /// the level changed.
    pub fn look(&mut self, now: Duration, used: u64, full: bool) -> bool {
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
            self.spare = None;
            self.level = (self.level + 1).min(LEVELS.len() - 1);
        } else if used < limit / 10 * 6 {
            let since = *self.spare.get_or_insert(now);
            if now >= since + SPARE {
                self.spare = None;
                self.level = self.level.saturating_sub(1);
            }
        } else {
            self.spare = None;
        }
        self.level != before
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const START: Duration = Duration::ZERO;

    #[test]
    fn nothing_is_given_up_while_all_fits() {
        let mut budget = Budget::default();
        assert!(!budget.look(START, u64::MAX, false));
        assert_eq!(budget.level(), LEVELS[0]);
        assert_eq!(budget.level().distance, 1.0);
    }

    #[test]
    fn what_fills_the_gpu_is_learned() {
        let mut budget = Budget::default();
        assert!(budget.look(START, 1000, true));
        assert_eq!((budget.limit, budget.level), (Some(900), 1));
        // In between, it stays as it is.
        assert!(!budget.look(START, 800, false));
        assert!(budget.look(START, 901, false));
        assert_eq!(budget.level, 2);
        // The last level stays, however much is used.
        for _ in 0..10 {
            budget.look(START, 2000, false);
        }
        assert_eq!(budget.level(), LEVELS[4]);
    }

    #[test]
    fn more_is_loaded_again_only_after_a_while() {
        let mut budget = Budget::new(Some(1000));
        let at = Duration::from_secs;
        budget.look(at(0), 1001, false);
        // However many looks there are meanwhile.
        for second in 1..=60 {
            assert!(!budget.look(at(second), 500, false));
        }
        // A full moment starts the wait again.
        assert!(!budget.look(at(61), 700, false));
        assert!(!budget.look(at(62), 500, false));
        assert!(!budget.look(at(121), 500, false));
        assert!(budget.look(at(122), 500, false));
        assert_eq!(budget.level, 0);
    }

    #[test]
    fn a_look_is_due_in_time_or_once_much_is_loaded() {
        let mut looks = Looks::default();
        assert!(looks.is_due_at(START, 0));
        let last = Duration::from_secs(10);
        looks.last = Some((last, 1000));
        assert!(!looks.is_due_at(last, 999 + GROWTH));
        assert!(looks.is_due_at(last, 1000 + GROWTH));
        // Less than before is no reason.
        assert!(!looks.is_due_at(last + EVERY / 2, 0));
        assert!(looks.is_due_at(last + EVERY, 0));
    }
}

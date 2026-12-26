//! The player's record, as the game and Steam have saved it: experience, distances and
//! achievements from Steam's copy of the statistics, medals and scenario results from the
//! game's scenario database. It is only read; drives in our viewer are not recorded.

mod keyvalues;
mod record;
mod steam;

use std::path::Path;

pub use record::{Outcome, Record};
pub use steam::{Achievement, Steam};

/// Everything known about the player.
#[derive(Default)]
pub struct Profile {
    pub steam: Steam,
    pub record: Record,
}

impl Profile {
    /// Reads what there is; anything missing is left empty.
    pub fn load(game: &Path) -> Self {
        Self {
            steam: Steam::load(game),
            record: Record::load(game),
        }
    }
}

/// The level reached with `xp` experience points.
// The game's own rule: level n starts at 75 n (n + 1).
pub fn level(xp: u32) -> u32 {
    (((5625.0 + 300.0 * f64::from(xp)).sqrt() - 75.0) / 150.0).floor() as u32
}

/// The experience points at which `level` starts.
pub fn xp_for_level(level: u32) -> u32 {
    75u32.saturating_mul(level).saturating_mul(level + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_start_where_the_rule_says() {
        assert_eq!(level(0), 0);
        assert_eq!(level(149), 0);
        assert_eq!(level(150), 1);
        assert_eq!(level(xp_for_level(21)), 21);
        assert_eq!(level(xp_for_level(21) - 1), 20);
    }
}

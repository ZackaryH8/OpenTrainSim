//! Finds the phrases that unscramble `.sbn` files in the player's own copy of the game, so that
//! none of them are kept here (spec: `formats/pack-encryption.md`, "Where the phrases are").

use std::path::Path;

const COUNT: usize = 10;
const LENGTH: usize = 20;
/// Each phrase ends in a zero byte and starts at a multiple of 8, which leaves 4 zeros between.
const STRIDE: usize = LENGTH + 4;

/// The builds of the game that hold the phrases, in its `plugins` folder. The first one found
/// is used.
const HOLDERS: [&str; 3] = [
    "GameManagerVC64.dll",
    "GameManagerDX12_VC64.dll",
    "GameManagerVC.dll",
];

/// The phrases, in the order the seed picks them.
#[derive(Clone, PartialEq, Eq)]
pub struct Phrases([[u8; LENGTH]; COUNT]);

impl Phrases {
    /// Reads them from the game installed in `game`, the folder that holds `Assets`.
    pub fn of_game(game: &Path) -> Option<Self> {
        HOLDERS.iter().find_map(|name| {
            let path = crate::find_ignoring_case(game, &format!("plugins/{name}"))?;
            Self::find(&std::fs::read(path).ok()?)
        })
    }

    /// Finds them by their shape, since their place differs per build: ten texts of 20
    /// characters in a row. `None` if there is no such row, or more than one.
    pub fn find(program: &[u8]) -> Option<Self> {
        let mut rows = program
            .windows(STRIDE * COUNT)
            .filter(|row| row[LENGTH] == 0 && is_row(row));
        let row = rows.next()?;
        if rows.next().is_some() {
            return None;
        }
        Some(Self(std::array::from_fn(|index| {
            std::array::from_fn(|at| rot13(row[index * STRIDE + at]))
        })))
    }

    /// The phrase for the seed of a file name.
    pub fn pick(&self, seed: u32) -> &[u8] {
        &self.0[seed as usize % COUNT]
    }
}

fn is_row(row: &[u8]) -> bool {
    row.chunks(STRIDE).all(|entry| {
        let (text, end) = entry.split_at(LENGTH);
        end.iter().all(|&byte| byte == 0) && text.iter().all(|byte| matches!(byte, b' '..=b'~'))
    })
}

/// The game stores the phrases with their letters moved 13 places.
fn rot13(byte: u8) -> u8 {
    match byte {
        b'a'..=b'z' => (byte - b'a' + 13) % 26 + b'a',
        b'A'..=b'Z' => (byte - b'A' + 13) % 26 + b'A',
        _ => byte,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A made-up program part with ten made-up phrases, `Nnnn...0` to `Nnnn...9` as stored.
    pub(crate) fn row() -> Vec<u8> {
        (0..COUNT)
            .flat_map(|index| format!("N{}{index}\0\0\0\0", "n".repeat(LENGTH - 2)).into_bytes())
            .collect()
    }

    #[test]
    fn finds_the_row_wherever_it_is() {
        let program = [&[0, 7, 200][..], &row(), b"\0other text\0"].concat();
        let found = Phrases::find(&program).unwrap();
        assert_eq!(found.pick(0), b"Aaaaaaaaaaaaaaaaaaa0");
        assert_eq!(found.pick(23), b"Aaaaaaaaaaaaaaaaaaa3");
    }

    #[test]
    fn gives_nothing_without_exactly_one_row() {
        assert!(Phrases::find(b"").is_none());
        assert!(Phrases::find(&row()[STRIDE..]).is_none());
        let twice = [row(), vec![0; 8], row()].concat();
        assert!(Phrases::find(&twice).is_none());
    }
}

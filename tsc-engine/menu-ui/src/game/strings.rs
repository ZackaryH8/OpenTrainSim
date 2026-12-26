//! The game's own text, from `Languages/en.lan`.

use std::collections::HashMap;
use std::path::Path;

/// Strings by key, in lower case. The movies leave out the `rs_txt_` the file's keys start
/// with, so each string is kept under both names.
pub fn read(game: &Path) -> HashMap<String, String> {
    let mut strings = assets::find_file(&game.join("Languages"), "en.lan")
        .and_then(|file| assets::read_file(file).ok())
        .map(|bytes| world::read_strings(&bytes))
        .unwrap_or_default();
    let short: Vec<(String, String)> = strings
        .iter()
        .filter_map(|(key, text)| Some((key.strip_prefix("rs_txt_")?.to_owned(), text.clone())))
        .collect();
    for (key, text) in short {
        strings.entry(key).or_insert(text);
    }
    strings
}

/// The text of `key`; the key as words if the game has none.
pub fn text(strings: &HashMap<String, String>, key: &str) -> String {
    let key = key.strip_prefix('$').unwrap_or(key);
    // The movies write some keys with spaces where the file has underscores.
    let wanted = key.to_ascii_lowercase();
    let found = strings.get(&wanted);
    match found.or_else(|| strings.get(&wanted.replace(' ', "_"))) {
        Some(text) => text.clone(),
        None => words(key),
    }
}

/// `START_HERE` as `Start Here`.
fn words(key: &str) -> String {
    let words: Vec<String> = key
        .split(['_', ' '])
        .filter(|word| !word.is_empty())
        .map(|word| {
            let mut chars = word.chars();
            let first = chars.next().map(|c| c.to_ascii_uppercase()).into_iter();
            first.chain(chars.map(|c| c.to_ascii_lowercase())).collect()
        })
        .collect();
    words.join(" ")
}

//! Where saved games are kept: `opentrainsim/saves` in the folder for the user's data
//! (`%APPDATA%` on Windows), one for each scenario as the game itself has it
//! (spec: `save-load.md`). The game's own `CurrentSave.bin` is left alone.

use std::io;
use std::path::{Path, PathBuf};

/// The file for a scenario of a route, given the folders of both. `None` where there is no home
/// folder.
pub fn file(route: &Path, scenario: &Path) -> Option<PathBuf> {
    in_folder(&folder()?.join("saves"), route, scenario)
}

/// A new file for a picture of the window, taken `seconds` after 1970, in
/// `opentrainsim/screenshots`.
pub fn picture(seconds: u64) -> Option<PathBuf> {
    Some(folder()?.join(format!("screenshots/{seconds}.png")))
}

fn folder() -> Option<PathBuf> {
    let set = |name| std::env::var_os(name).filter(|value| !value.is_empty());
    let data = set("XDG_DATA_HOME")
        .or_else(|| cfg!(windows).then(|| set("APPDATA")).flatten())
        .map(PathBuf::from)
        .or_else(|| set("HOME").map(|home| Path::new(&home).join(".local/share")))?;
    Some(data.join("opentrainsim"))
}

fn in_folder(saves: &Path, route: &Path, scenario: &Path) -> Option<PathBuf> {
    let mut name = scenario.file_name()?.to_owned();
    name.push(".save");
    Some(saves.join(route.file_name()?).join(name))
}

/// Puts `text` in `file`. One that is there already stays whole if that fails.
pub fn write(file: &Path, text: &str) -> io::Result<()> {
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let new = file.with_extension("new");
    std::fs::write(&new, text)?;
    std::fs::rename(&new, file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_scenario_of_each_route_has_its_own_file() {
        let file = |route: &str, scenario: &str| {
            in_folder(Path::new("/saves"), Path::new(route), Path::new(scenario))
        };
        let own = file("/Routes/0001", "/Routes/0001/Scenarios/ab-c.d");
        assert_eq!(own, Some(PathBuf::from("/saves/0001/ab-c.d.save")));
        assert_eq!(file("/", "/Scenarios/a"), None);
    }
}

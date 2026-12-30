//! Where the game is: set by the program, named in `RAILWORKS_DIR`, or found through Steam.

use std::path::{Path, PathBuf};
use std::sync::{OnceLock, RwLock};

static CHOSEN: RwLock<Option<PathBuf>> = RwLock::new(None);

/// The folder the game has inside a Steam library.
const IN_LIBRARY: &str = "steamapps/common/RailWorks";

/// Makes [`install_dir`] answer `folder`.
pub fn set_install_dir(folder: PathBuf) {
    *CHOSEN.write().unwrap_or_else(|e| e.into_inner()) = Some(folder);
}

/// The game's folder: the one set, else `RAILWORKS_DIR`, else the one Steam has. Where there is
/// none of these, a folder that does not exist.
pub fn install_dir() -> PathBuf {
    static FOUND: OnceLock<Option<PathBuf>> = OnceLock::new();
    if let Some(chosen) = CHOSEN.read().unwrap_or_else(|e| e.into_inner()).clone() {
        return chosen;
    }
    if let Some(named) = std::env::var_os("RAILWORKS_DIR") {
        return named.into();
    }
    FOUND
        .get_or_init(detect_install_dir)
        .clone()
        .unwrap_or_else(|| PathBuf::from("RailWorks"))
}

/// The language Steam runs the game in, as blueprints name it: `German`, or a code such as `ja`
/// for one they have no field for. `English` for a language the game does not know (the table in
/// 0x1805d64e0) and if Steam's manifest does not say.
pub fn game_language() -> &'static str {
    static FOUND: OnceLock<&'static str> = OnceLock::new();
    FOUND.get_or_init(|| {
        // The game is in `steamapps/common/RailWorks`.
        let manifest = install_dir().join("../../appmanifest_24010.acf");
        std::fs::read_to_string(manifest)
            .ok()
            .and_then(|text| language_of(&text))
            .unwrap_or("English")
    })
}

fn language_of(manifest: &str) -> Option<&'static str> {
    let line = manifest
        .lines()
        .find(|line| line.trim_start().starts_with("\"language\""))?;
    Some(
        match line.split('"').nth(3)?.to_ascii_lowercase().as_str() {
            "german" => "German",
            "spanish" => "Spanish",
            "russian" => "Russian",
            "polish" => "Polish",
            "french" => "French",
            "italian" => "Italian",
            "dutch" => "Dutch",
            "japanese" => "ja",
            "schinese" | "chinese" => "zh",
            "arabic" => "ar",
            _ => "English",
        },
    )
}

/// Whether `folder` holds the game's content.
pub fn is_game_dir(folder: &Path) -> bool {
    folder.join("Content/Routes").is_dir() && folder.join("Assets").is_dir()
}

/// The game at or just under `folder`, which may be the game's own, a Steam library, its
/// `steamapps` or its `common`.
pub fn find_game_in(folder: &Path) -> Option<PathBuf> {
    ["", "RailWorks", "common/RailWorks", IN_LIBRARY]
        .into_iter()
        .map(|below| {
            if below.is_empty() {
                folder.to_owned()
            } else {
                folder.join(below)
            }
        })
        .find(|candidate| is_game_dir(candidate))
}

/// Looks for the game where Steam says its libraries are.
pub fn detect_install_dir() -> Option<PathBuf> {
    let (mut games, steams) = places();
    for steam in steams {
        games.push(steam.join(IN_LIBRARY));
        let list = std::fs::read_to_string(steam.join("steamapps/libraryfolders.vdf"));
        games.extend(
            libraries(&list.unwrap_or_default())
                .into_iter()
                .map(|library| library.join(IN_LIBRARY)),
        );
    }
    games.into_iter().find(|game| is_game_dir(game))
}

/// Folders the game may be in outright, and folders Steam may be in.
#[cfg(windows)]
fn places() -> (Vec<PathBuf>, Vec<PathBuf>) {
    use winreg::RegKey;
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};

    let read = |root, key: &str, value: &str| {
        RegKey::predef(root)
            .open_subkey(key)
            .and_then(|key| key.get_value::<String, _>(value))
            .ok()
            .map(PathBuf::from)
    };
    // The game's installer notes its own folder.
    let games = read(
        HKEY_LOCAL_MACHINE,
        r"SOFTWARE\WOW6432Node\RailSimulator.com\RailWorks",
        "Install_Path",
    );
    let mut steams: Vec<_> = [
        read(HKEY_CURRENT_USER, r"Software\Valve\Steam", "SteamPath"),
        read(
            HKEY_LOCAL_MACHINE,
            r"SOFTWARE\WOW6432Node\Valve\Steam",
            "InstallPath",
        ),
    ]
    .into_iter()
    .flatten()
    .collect();
    steams.push(PathBuf::from(r"C:\Program Files (x86)\Steam"));
    (games.into_iter().collect(), steams)
}

/// Folders the game may be in outright, and folders Steam may be in.
#[cfg(not(windows))]
fn places() -> (Vec<PathBuf>, Vec<PathBuf>) {
    let steams = std::env::var_os("HOME").map_or_else(Vec::new, |home| {
        [
            ".local/share/Steam",
            "Library/Application Support/Steam",
            ".steam/steam",
            ".var/app/com.valvesoftware.Steam/.local/share/Steam",
            "snap/steam/common/.local/share/Steam",
        ]
        .iter()
        .map(|below| Path::new(&home).join(below))
        .collect()
    });
    (Vec::new(), steams)
}

/// The `"path"` entries of Steam's `libraryfolders.vdf`.
fn libraries(list: &str) -> Vec<PathBuf> {
    list.lines()
        .filter_map(|line| line.trim().strip_prefix("\"path\""))
        .filter_map(|rest| rest.trim().strip_prefix('"')?.strip_suffix('"'))
        .map(|path| PathBuf::from(path.replace(r"\\", r"\")))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_manifest_names_the_language() {
        let manifest = "\t\"UserConfig\"\n\t{\n\t\t\"language\"\t\t\"german\"\n\t}\n";
        assert_eq!(language_of(manifest), Some("German"));
        assert_eq!(language_of("\"language\" \"danish\""), Some("English"));
        assert_eq!(language_of("\"language\" \"schinese\""), Some("zh"));
        assert_eq!(language_of("\"name\" \"x\""), None);
    }

    #[test]
    fn reads_steams_libraries() {
        let list = "\"libraryfolders\"\n{\n\t\"0\"\n\t{\n\t\t\"path\"\t\t\"D:\\\\Games\\\\Steam\"\n\
                    \t\t\"label\"\t\t\"\"\n\t}\n\t\"1\"\n\t{\n\t\t\"path\"\t\t\"/mnt/a b\"\n\t}\n}\n";
        assert_eq!(
            libraries(list),
            [PathBuf::from(r"D:\Games\Steam"), PathBuf::from("/mnt/a b")]
        );
    }

    #[test]
    fn finds_the_game_from_a_folder_above_it() {
        let root = std::env::temp_dir().join(format!("ots-install-{}", std::process::id()));
        let game = root.join(IN_LIBRARY);
        std::fs::create_dir_all(game.join("Content/Routes")).unwrap();
        std::fs::create_dir_all(game.join("Assets")).unwrap();
        for from in [&game, &root, &root.join("steamapps")] {
            assert_eq!(find_game_in(from).as_ref(), Some(&game));
        }
        assert_eq!(find_game_in(&game.join("Assets")), None);
        std::fs::remove_dir_all(root).unwrap();
    }
}

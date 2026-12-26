//! What the menus open outside themselves: web pages, folders and manuals.

use std::path::Path;
use std::process::{Command, Stdio};

use ruffle_core::external::Value;

use super::values::text;
use super::{Game, pictures};

const WORKSHOP: &str = "https://steamcommunity.com/app/24010/workshop/";
const WORKSHOP_TERMS: &str = "https://steamcommunity.com/sharedfiles/workshoplegalagreement";
const WORKSHOP_ITEM: &str = "https://steamcommunity.com/sharedfiles/filedetails/?id=";

impl Game {
    /// Answers a call that opens something or empties the cache; `None` for any other. Steam's
    /// overlay is not there, so its pages open in the browser.
    pub(super) fn outside(&mut self, name: &str, args: &[Value]) -> Option<Value> {
        let first = text(args.first());
        match name {
            "OpenBrowserToURL" | "OpenSteamOverlayToURL" => browse(first),
            "SteamWorkshop::OpenWorkshopOverlay" => browse(WORKSHOP),
            "SteamWorkshop::OpenWorkshopEULAOverlay" => browse(WORKSHOP_TERMS),
            "SteamWorkshop::OpenOverlayToWorkshopItem" => {
                if let Some(id) = item(args.first()) {
                    browse(&format!("{WORKSHOP_ITEM}{id}"));
                }
            }
            // Nothing to list without Steam: only say that that was all.
            "SteamWorkshop::EnumerateBrowsedWorkshopItems"
            | "SteamWorkshop::EnumerateUserPublishedWorkshopItems"
            | "SteamWorkshop::EnumerateUserSubscribedWorkshopItems" => {
                self.screen_replies.push(text(args.get(1)).to_owned());
            }
            "OpenFolder" => self.open_folder(Path::new(first)),
            "ViewManuals" => {
                let manuals = self.folder.join("Manuals");
                let english = manuals.join("EN");
                self.open_folder(if english.is_dir() { &english } else { &manuals });
            }
            "ClearCache" => {
                pictures::clear();
                self.images.clear();
            }
            _ => return None,
        }
        Some(Value::Undefined)
    }

    /// Shows a folder of the game in the file manager, and nothing else.
    fn open_folder(&self, folder: &Path) {
        let inside = folder.canonicalize().ok().filter(|folder| {
            let game = self.folder.canonicalize();
            folder.is_dir() && game.is_ok_and(|game| folder.starts_with(game))
        });
        match inside {
            Some(folder) => open(&folder.display().to_string()),
            None => eprintln!("not a folder of the game: {}", folder.display()),
        }
    }
}

fn browse(address: &str) {
    if is_web(address) {
        open(address);
    } else {
        eprintln!("not a web page: {address:?}");
    }
}

fn is_web(address: &str) -> bool {
    let rest = address
        .strip_prefix("https://")
        .or_else(|| address.strip_prefix("http://"));
    rest.is_some_and(|rest| !rest.is_empty()) && !address.contains(char::is_whitespace)
}

/// The number of a workshop item, which the movies pass as text or as a number.
fn item(value: Option<&Value>) -> Option<u64> {
    match value? {
        Value::Number(id) if *id >= 1.0 => Some(*id as u64),
        Value::String(id) => id.parse().ok().filter(|&id| id > 0),
        _ => None,
    }
}

/// Hands an address or folder to the desktop. A scripted run only says so.
fn open(what: &str) {
    println!("open {what}");
    if std::env::var_os("MENU_SCRIPT").is_some() {
        return;
    }
    let program = match std::env::consts::OS {
        "windows" => "explorer",
        "macos" => "open",
        _ => "xdg-open",
    };
    let mut command = Command::new(program);
    command
        .arg(what)
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    match command.spawn() {
        // Waited for, so that it does not stay behind as a finished process.
        Ok(mut child) => drop(std::thread::spawn(move || child.wait())),
        Err(error) => eprintln!("{program}: {error}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opens_only_web_pages() {
        assert!(is_web("https://forums.dovetailgames.com"));
        assert!(!is_web("file:///etc/passwd"));
        assert!(!is_web("https://"));
        assert!(!is_web("--help"));
        assert!(!is_web("https://a.example/ b"));
    }

    #[test]
    fn reads_workshop_numbers() {
        assert_eq!(item(Some(&Value::String("123".into()))), Some(123));
        assert_eq!(item(Some(&Value::Number(5.0))), Some(5));
        assert_eq!(item(Some(&Value::String("x".into()))), None);
        assert_eq!(item(Some(&Value::Number(0.0))), None);
    }
}

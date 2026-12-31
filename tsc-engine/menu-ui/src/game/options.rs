//! The settings screen's options, which the game numbers. They start as the game has them in
//! `Content/PlayerProfiles.bin`, which is only read. What the player changes here is kept in
//! `~/.config/opentrainsim/menu-options`, and the options our viewer has too go to its own
//! `settings` beside it, so that both programs show and use the same ones.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serz::lookup::{self, elements};
use serz::{Element, Value};

/// The options the game keeps in the player's profile.
#[rustfmt::skip]
const FIELDS: [(i64, &str); 63] = [
    (0, "GameplayControlMethod"), (2, "GameplayScored"), (3, "GameplayNavigationBoards"),
    (4, "GameplayUserHints"), (5, "GameplayCouplingOverride"), (6, "GameplayAutoFireman"),
    (7, "GameplayScenarioAlert"), (8, "GameplayFreeRoamAI"), (9, "GameplayAutoCoupling"),
    (10, "GameplayScenarioMarker"), (11, "GameplayTrainJumpAlert"),
    (12, "GameplayPassengerCharacters"), (13, "GameplayLanguageDialogDismissed"),
    (14, "GameplayExceedPermissibleBrakes"), (EXIT_ON_SPAD, "GameplayExitOnSPAD"),
    (16, "GameplayShowWarningIcons"), (17, "GameplayHUDState"), (18, "GameplayHUDOpacity"),
    (19, "GameplayPauseMessages"), (20, "ShowVideo"), (21, "GraphicsBrightness"),
    (22, "DetailHighDetailShadows"), (23, "DetailParticles"), (24, "DetailPassengerCharacters"),
    (25, "DetailLowDetailShadows"), (26, "DetailViewDistance"), (27, "DetailWater"),
    (28, "DetailProceduralFlora"), (29, "DetailObjectLOD"), (30, "DetailShadowQuality"),
    (31, "DetailTerrainTexture"), (32, "DetailObjectTexture"), (33, "DetailShaders"),
    (35, "DetailPostProcessingBL"), (36, "DetailPostProcessingDOF"),
    (37, "DetailHeadLightFlares"), (38, "LegacyShader"), (39, "MasterDetail"),
    (40, "ScreenResX"), (41, "ScreenResY"), (42, "ScreenLayout"), (FULLSCREEN, "FullScreen"),
    (ANTIALIASING, "Antialiasing"), (45, "TextureFiltering"), (46, "TSXEnabled"),
    (VOLUME, "SoundMasterVolume"), (AMBIENT_VOLUME, "SoundAmbientVolume"), (SOUND_EFFECTS, "SoundEAX"),
    (50, "SoftwareMixing"), (51, "BackgroundMusic"), (52, "ControllerType"),
    (53, "ControllerSensitivity"), (54, "ControllerInvertY"), (55, "ControllerVibration"),
    (56, "DynamicCloudsEnabled"), (57, "SSAOEnabled"), (58, "CamDofLevel"),
    (59, "CamMotionBlurEnabled"), (60, "AmbientLevel"), (61, "ContrastLevel"),
    (62, "LightLevel"), (FOV, "FOV"), (64, "BloomLevel"),
];

const EXIT_ON_SPAD: i64 = 15;
const FULLSCREEN: i64 = 43;
const ANTIALIASING: i64 = 44;
const FOV: i64 = 63;
const VOLUME: i64 = 47;
const AMBIENT_VOLUME: i64 = 48;
const SOUND_EFFECTS: i64 = 49;

/// The options our viewer has too, with its names for them.
const SHARED: [(i64, &str); 7] = [
    (EXIT_ON_SPAD, "exit_on_spad"),
    (FULLSCREEN, "fullscreen"),
    (ANTIALIASING, "antialiasing"),
    (FOV, "fov"),
    (VOLUME, "volume"),
    (AMBIENT_VOLUME, "ambient_volume"),
    (SOUND_EFFECTS, "sound_effects"),
];

/// The options that `ResetGraphicsOptions` resets, by the movie's list.
fn is_graphics(option: i64) -> bool {
    matches!(option, 22..=36 | 38..=41 | FULLSCREEN | 57..=59)
}

/// Option numbers and their values.
#[derive(Default)]
pub struct Options {
    /// As the game has them.
    game: BTreeMap<i64, i64>,
    /// As saved here.
    saved: BTreeMap<i64, i64>,
    /// Set, but not saved yet.
    pending: BTreeMap<i64, i64>,
}

impl Options {
    /// The options as last saved; the game's own where nothing is.
    pub fn load(game: &Path) -> Self {
        let profile = assets::read_file(game.join("Content/PlayerProfiles.bin"))
            .ok()
            .and_then(|bytes| serz::read(&bytes).ok().flatten());
        Self {
            game: profile.map_or_else(BTreeMap::new, |document| from_profile(&document.root)),
            saved: parse(&read("menu-options")),
            pending: BTreeMap::new(),
        }
    }

    pub fn get(&self, option: i64) -> i64 {
        self.find(option, &read("settings"))
    }

    fn find(&self, option: i64, viewer: &str) -> i64 {
        let own = || self.saved.get(&option).or_else(|| self.game.get(&option));
        if let Some(value) = self.pending.get(&option) {
            return *value;
        }
        match from_viewer(option, viewer) {
            // The viewer does not tell the game's two kinds of full screen apart.
            Some(1) if option == FULLSCREEN => own().copied().filter(|&v| v > 0).unwrap_or(1),
            Some(value) => value,
            None => own().copied().unwrap_or(0),
        }
    }

    pub fn set(&mut self, option: i64, value: i64) {
        self.pending.insert(option, value);
    }

    /// Puts the graphics options back to the game's own.
    pub fn reset_graphics(&mut self) {
        self.saved.retain(|&option, _| !is_graphics(option));
        self.pending.retain(|&option, _| !is_graphics(option));
        // The viewer's file would still have the old one.
        let fullscreen = self.game.get(&FULLSCREEN).copied().unwrap_or(0);
        self.pending.insert(FULLSCREEN, fullscreen);
    }

    pub fn save(&mut self) {
        let before = read("settings");
        // Only what was changed, or the viewer would lose a value the movie cannot show.
        self.pending
            .retain(|&option, value| from_viewer(option, &before) != Some(*value));
        let after = to_viewer(&before, &self.pending);
        if after != before {
            write("settings", &after);
        }
        self.saved.append(&mut self.pending);
        let text: String = self
            .saved
            .iter()
            .map(|(option, value)| format!("{option}={value}\n"))
            .collect();
        write("menu-options", &text);
    }
}

fn from_profile(root: &Element) -> BTreeMap<i64, i64> {
    let mut pending = vec![root];
    while let Some(element) = pending.pop() {
        if &*element.name == "cPlayerProfile" {
            let read = |&(option, name): &(i64, &str)| {
                let value = match lookup::value(element, name)? {
                    Value::Bool(on) => i64::from(*on),
                    value => lookup::integer(value)?,
                };
                Some((option, value))
            };
            return FIELDS.iter().filter_map(read).collect();
        }
        pending.extend(elements(element));
    }
    BTreeMap::new()
}

/// The value of an option in the text of the viewer's settings.
fn from_viewer(option: i64, settings: &str) -> Option<i64> {
    let (_, key) = SHARED.iter().find(|(shared, _)| *shared == option)?;
    let mut lines = settings.lines().filter_map(|line| line.split_once('='));
    match lines.find(|(found, _)| found == key)?.1 {
        "true" => Some(1),
        "false" => Some(0),
        value => value.parse::<f64>().ok().map(|value| value.round() as i64),
    }
}

/// The text of the viewer's settings with `changed` options put in; the other lines stay.
fn to_viewer(settings: &str, changed: &BTreeMap<i64, i64>) -> String {
    let mut text = settings.to_owned();
    for (option, key) in SHARED {
        if let Some(value) = changed.get(&option) {
            let value = match option {
                FULLSCREEN | EXIT_ON_SPAD | SOUND_EFFECTS => (*value != 0).to_string(),
                _ => value.to_string(),
            };
            text = with_line(&text, key, &value);
        }
    }
    text
}

/// Settings text with the line of `key` set to `value`; the other lines stay.
pub fn with_line(settings: &str, key: &str, value: &str) -> String {
    let mut lines: Vec<String> = settings.lines().map(str::to_owned).collect();
    let line = format!("{key}={value}");
    let is_key = |line: &String| line.split_once('=').is_some_and(|(found, _)| found == key);
    match lines.iter().position(is_key) {
        Some(old) => lines[old] = line,
        None => lines.push(line),
    }
    lines.iter().map(|line| format!("{line}\n")).collect()
}

/// A file of ours in the config folder; empty if there is none.
pub fn read(name: &str) -> String {
    let text = file(name).and_then(|file| std::fs::read_to_string(file).ok());
    text.unwrap_or_default()
}

pub fn write(name: &str, text: &str) {
    let Some(file) = file(name) else { return };
    let saved = file
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| std::fs::write(&file, text));
    if let Err(error) = saved {
        eprintln!("cannot save {}: {error}", file.display());
    }
}

/// Where a file of ours is kept.
pub fn file(name: &str) -> Option<PathBuf> {
    let set = |name| std::env::var_os(name).filter(|value| !value.is_empty());
    let config = set("XDG_CONFIG_HOME")
        .or_else(|| cfg!(windows).then(|| set("APPDATA")).flatten())
        .map(PathBuf::from)
        .or_else(|| Some(PathBuf::from(set("HOME")?).join(".config")))?;
    Some(config.join("opentrainsim").join(name))
}

/// Lines of `number=value`; others are left out.
fn parse(text: &str) -> BTreeMap<i64, i64> {
    text.lines()
        .filter_map(|line| {
            let (option, value) = line.split_once('=')?;
            Some((option.trim().parse().ok()?, value.trim().parse().ok()?))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const VIEWER: &str = "hud=off\nfov=62.5\nantialiasing=3\nfullscreen=true\ngame=/a=b\n";

    #[test]
    fn takes_the_games_values_from_the_profile() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<cRecordSet xmlns:d="http://www.kuju.com/TnT/2003/Delta" d:version="1.0">
  <Record><cPlayerProfile d:id="1">
    <GameplayHUDOpacity d:type="sInt32">80</GameplayHUDOpacity>
    <ShowVideo d:type="bool">1</ShowVideo>
  </cPlayerProfile></Record>
</cRecordSet>"#;
        let found = from_profile(&serz::read_xml(xml).unwrap().unwrap().root);
        assert_eq!(found, BTreeMap::from([(18, 80), (20, 1)]));
    }

    #[test]
    fn the_viewers_settings_come_before_saved_ones() {
        let mut options = Options {
            game: BTreeMap::from([(18, 80), (ANTIALIASING, 1), (FULLSCREEN, 2)]),
            saved: BTreeMap::from([(18, 70), (ANTIALIASING, 5)]),
            pending: BTreeMap::new(),
        };
        assert_eq!(options.find(18, VIEWER), 70);
        assert_eq!(options.find(ANTIALIASING, VIEWER), 3);
        assert_eq!(options.find(ANTIALIASING, ""), 5);
        assert_eq!(options.find(FULLSCREEN, VIEWER), 2);
        assert_eq!(options.find(1, VIEWER), 0);
        options.set(ANTIALIASING, 6);
        assert_eq!(options.find(ANTIALIASING, VIEWER), 6);
    }

    #[test]
    fn changes_only_its_own_lines_of_the_viewers_settings() {
        let changed = BTreeMap::from([
            (18, 5),
            (ANTIALIASING, 6),
            (EXIT_ON_SPAD, 1),
            (SOUND_EFFECTS, 1),
        ]);
        assert_eq!(
            to_viewer(VIEWER, &changed),
            "hud=off\nfov=62.5\nantialiasing=6\nfullscreen=true\ngame=/a=b\nexit_on_spad=true\nsound_effects=true\n"
        );
    }

    #[test]
    fn resetting_graphics_leaves_the_rest() {
        let mut options = Options {
            game: BTreeMap::from([(30, 3), (47, 74)]),
            saved: BTreeMap::from([(30, 1), (47, 10)]),
            pending: BTreeMap::from([(26, 4)]),
        };
        options.reset_graphics();
        assert_eq!(
            [30, 47, 26].map(|option| options.find(option, "")),
            [3, 10, 0]
        );
    }
}

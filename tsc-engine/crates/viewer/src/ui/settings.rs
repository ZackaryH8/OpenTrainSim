//! What the player chose last time, kept in `opentrainsim/settings` in the config folder.

use std::path::{Path, PathBuf};

use crate::hud::Mode;

#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    pub hud: Mode,
    /// The HUD drawn with the game's own pictures instead of ours.
    pub classic_hud: bool,
    /// How far to see on a route, kilometres.
    pub distance: u32,
    pub vsync: bool,
    pub fullscreen: bool,
    pub show_fps: bool,
    /// Folder name of the route picked last.
    pub route: String,
    /// The consist's `.bin` picked last.
    pub train: String,
    /// Scenario folder name and spawn number picked last.
    pub start: (String, usize),
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            hud: Mode::Full,
            classic_hud: false,
            distance: 4,
            vsync: true,
            fullscreen: false,
            show_fps: false,
            route: String::new(),
            train: String::new(),
            start: (String::new(), 0),
        }
    }
}

/// `None` where there is no home folder.
pub fn file() -> Option<PathBuf> {
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| Path::new(&home).join(".config")))?;
    Some(config.join("opentrainsim/settings"))
}

impl Settings {
    /// Lines of `key=value`; what cannot be read keeps its default.
    pub fn parse(text: &str) -> Self {
        let mut settings = Self::default();
        for (key, value) in text.lines().filter_map(|line| line.split_once('=')) {
            let on = value == "true";
            match key {
                "hud" => {
                    settings.hud = match value {
                        "minimal" => Mode::Minimal,
                        "off" => Mode::Off,
                        _ => Mode::Full,
                    }
                }
                "classic_hud" => settings.classic_hud = on,
                "distance" => {
                    if let Ok(distance) = value.parse::<u32>() {
                        settings.distance = distance.clamp(1, 16);
                    }
                }
                "vsync" => settings.vsync = on,
                "fullscreen" => settings.fullscreen = on,
                "show_fps" => settings.show_fps = on,
                "route" => settings.route = value.to_owned(),
                "train" => settings.train = value.to_owned(),
                "scenario" => settings.start.0 = value.to_owned(),
                "spawn" => settings.start.1 = value.parse().unwrap_or(0),
                _ => {}
            }
        }
        settings
    }

    pub fn write(&self) -> String {
        let hud = match self.hud {
            Mode::Full => "full",
            Mode::Minimal => "minimal",
            Mode::Off => "off",
        };
        format!(
            "hud={hud}\nclassic_hud={}\ndistance={}\nvsync={}\nfullscreen={}\nshow_fps={}\n\
             route={}\ntrain={}\nscenario={}\nspawn={}\n",
            self.classic_hud,
            self.distance,
            self.vsync,
            self.fullscreen,
            self.show_fps,
            self.route,
            self.train,
            self.start.0,
            self.start.1,
        )
    }

    pub fn load() -> Self {
        file()
            .and_then(|file| std::fs::read_to_string(file).ok())
            .map_or_else(Self::default, |text| Self::parse(&text))
    }

    pub fn save(&self) {
        let Some(file) = file() else { return };
        let written = file
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&file, self.write()));
        if let Err(error) = written {
            eprintln!("{}: {error}", file.display());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comes_back_as_written() {
        let settings = Settings {
            hud: Mode::Minimal,
            classic_hud: true,
            distance: 7,
            vsync: false,
            fullscreen: true,
            show_fps: true,
            route: "a-b".to_owned(),
            train: "/x/y=z.bin".to_owned(),
            start: ("s".to_owned(), 3),
        };
        assert_eq!(Settings::parse(&settings.write()), settings);
    }

    #[test]
    fn keeps_defaults_for_nonsense() {
        let settings = Settings::parse("distance=far\nwhat\nhud=loud\n");
        assert_eq!(settings, Settings::default());
    }
}

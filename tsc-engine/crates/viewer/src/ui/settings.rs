//! What the player chose last time, kept in `opentrainsim/settings` in the config folder.

use std::path::{Path, PathBuf};

use render::Antialiasing;

use crate::hud::Mode;

#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    pub hud: Mode,
    /// The HUD drawn with the game's own pictures instead of ours.
    pub classic_hud: bool,
    /// How far to see on a route, kilometres.
    pub distance: u32,
    /// The angle of the game's `-SetFOV`, degrees; `None` for the game's default.
    pub fov: Option<f32>,
    /// Which of [`Antialiasing::LEVELS`].
    pub antialiasing: usize,
    pub vsync: bool,
    pub fullscreen: bool,
    pub show_fps: bool,
    /// The game's `GameplayExitOnSPAD`: passing a signal at danger ends the drive.
    pub exit_on_spad: bool,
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
            fov: None,
            antialiasing: Antialiasing::DEFAULT_LEVEL,
            vsync: true,
            fullscreen: false,
            show_fps: false,
            exit_on_spad: false,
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
                "fov" => settings.fov = crate::args::parse_fov(value),
                "antialiasing" => {
                    if let Some(level) = value
                        .parse()
                        .ok()
                        .filter(|&level| level < Antialiasing::LEVELS.len())
                    {
                        settings.antialiasing = level;
                    }
                }
                "vsync" => settings.vsync = on,
                "fullscreen" => settings.fullscreen = on,
                "show_fps" => settings.show_fps = on,
                "exit_on_spad" => settings.exit_on_spad = on,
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
        let fov = self
            .fov
            .map_or("default".to_owned(), |degrees| degrees.to_string());
        format!(
            "hud={hud}\nclassic_hud={}\ndistance={}\nfov={fov}\nantialiasing={}\nvsync={}\nfullscreen={}\nshow_fps={}\n\
             exit_on_spad={}\nroute={}\ntrain={}\nscenario={}\nspawn={}\n",
            self.classic_hud,
            self.distance,
            self.antialiasing,
            self.vsync,
            self.fullscreen,
            self.show_fps,
            self.exit_on_spad,
            self.route,
            self.train,
            self.start.0,
            self.start.1,
        )
    }

    /// Steps the field of view through every 5 degrees and the default, which sits where it looks
    /// alike on a 16:9 screen.
    pub fn step_fov(&mut self, step: i32) {
        const ALIKE: f32 = 64.3;
        let mut angles: Vec<_> = (8..=24).map(|n| Some(n as f32 * 5.0)).collect();
        angles.insert(5, None);
        let key = |angle: Option<f32>| angle.unwrap_or(ALIKE);
        let now = key(self.fov);
        let next = if step < 0 {
            angles.iter().rev().find(|&&angle| key(angle) < now)
        } else {
            angles.iter().find(|&&angle| key(angle) > now)
        };
        if let Some(&next) = next {
            self.fov = next;
        }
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
            fov: Some(62.5),
            antialiasing: 6,
            vsync: false,
            fullscreen: true,
            show_fps: true,
            exit_on_spad: true,
            route: "a-b".to_owned(),
            train: "/x/y=z.bin".to_owned(),
            start: ("s".to_owned(), 3),
        };
        assert_eq!(Settings::parse(&settings.write()), settings);
    }

    #[test]
    fn the_field_of_view_steps_through_the_default() {
        let step = |fov, step| {
            let mut settings = Settings {
                fov,
                ..Settings::default()
            };
            settings.step_fov(step);
            settings.fov
        };
        assert_eq!(step(None, 1), Some(65.0));
        assert_eq!(step(None, -1), Some(60.0));
        assert_eq!(step(Some(60.0), 1), None);
        assert_eq!(step(Some(65.0), -1), None);
        // One set by hand goes to the nearest step, and the ends hold.
        assert_eq!(step(Some(92.5), 1), Some(95.0));
        assert_eq!(step(Some(120.0), 1), Some(120.0));
        assert_eq!(step(Some(40.0), -1), Some(40.0));
    }

    #[test]
    fn keeps_defaults_for_nonsense() {
        let settings = Settings::parse("distance=far\nfov=200\nantialiasing=12\nwhat\nhud=loud\n");
        assert_eq!(settings, Settings::default());
    }
}

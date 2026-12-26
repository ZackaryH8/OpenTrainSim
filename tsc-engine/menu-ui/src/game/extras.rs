//! What our own page in the menus asks for (`pages/OpenTrainSimMenu.as`): the viewer's settings
//! that the original screens have no controls for, the look of the menus, and a surprise drive.

use ruffle_core::external::Value;

use super::values::{number, object, text};
use super::{Game, options, pictures};

/// The viewer's settings the page can change, with what the viewer takes for ones not written.
const VIEWER: [(&str, &str); 9] = [
    ("hud", "full"),
    ("classic_hud", "false"),
    ("distance", "4"),
    ("fov", "default"),
    ("antialiasing", "2"),
    ("vsync", "true"),
    ("fullscreen", "false"),
    ("show_fps", "false"),
    ("exit_on_spad", "false"),
];
/// How the menus look, which is ours alone.
const LOOK: [(&str, &str); 2] = [("theme", "original"), ("accent", "amber")];

impl Game {
    /// Answers a call of our own page; `None` for any other.
    pub(super) fn extras(&mut self, name: &str, args: &[Value]) -> Option<Value> {
        let name = name.strip_prefix("OpenTrainSim::")?;
        let (key, value) = (text(args.first()), text(args.get(1)));
        Some(match name {
            "Get" => self.extra(key).into(),
            "Set" => {
                self.set_extra(key, value);
                Value::Undefined
            }
            "Facts" => {
                let scenarios = self.routes.iter().map(|route| route.scenarios.len()).sum();
                object([
                    ("routes", number(self.routes.len())),
                    ("trains", number(self.trains.len())),
                    ("scenarios", number(scenarios)),
                    ("version", env!("CARGO_PKG_VERSION").into()),
                ])
            }
            // Picks anything for Quick Drive, which `StartQuickDrive` then drives.
            "Surprise" => {
                if !self.randomise() {
                    return Some(Value::Null);
                }
                let picked = &self.selection;
                let route = &self.routes[picked.route];
                let (route_name, start) = (route.name.clone(), &route.starts[picked.start]);
                let (start, folder) = (start.label.clone(), route.folder.clone());
                let train = picked.train;
                object([
                    ("route", route_name.into()),
                    ("start", start.into()),
                    ("train", self.trains[train].name.clone().into()),
                    ("trainPicture", self.train_image(train).into()),
                    ("routePicture", pictures::route(&folder).into()),
                ])
            }
            _ => Value::Undefined,
        })
    }

    /// Has the player draw the screens in the chosen theme.
    pub fn use_theme(&self) {
        ruffle_core::set_dark_theme(self.extra("theme") == "dark");
    }

    fn extra(&self, key: &str) -> String {
        if let Some((_, usual)) = LOOK.iter().find(|(look, _)| *look == key) {
            return self.memory.get(key).unwrap_or(usual).to_owned();
        }
        let settings = options::read("settings");
        viewer_setting(&settings, key)
            .unwrap_or_default()
            .to_owned()
    }

    fn set_extra(&mut self, key: &str, value: &str) {
        if value.contains(['\n', '=']) {
            return;
        }
        if LOOK.iter().any(|(look, _)| *look == key) {
            self.memory.set(key, value);
            self.use_theme();
        } else if VIEWER.iter().any(|(setting, _)| *setting == key) {
            let settings = options::read("settings");
            options::write("settings", &options::with_line(&settings, key, value));
        }
    }
}

/// A viewer's setting as written in `settings`, or its default. `None` if the page has none such.
fn viewer_setting<'a>(settings: &'a str, key: &str) -> Option<&'a str> {
    let (_, usual) = VIEWER.iter().find(|(setting, _)| *setting == key)?;
    let mut lines = settings.lines().filter_map(|line| line.split_once('='));
    let written = lines.find(|(found, _)| *found == key);
    Some(written.map_or(usual, |(_, value)| value))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_viewers_settings() {
        let settings = "hud=off\ngame=/a\n";
        assert_eq!(viewer_setting(settings, "hud"), Some("off"));
        assert_eq!(viewer_setting(settings, "vsync"), Some("true"));
        // Not one the page may see.
        assert_eq!(viewer_setting(settings, "game"), None);
    }
}

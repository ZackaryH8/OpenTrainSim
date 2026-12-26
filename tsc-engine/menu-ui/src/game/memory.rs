//! What the menus remember of the player between runs: favourites, the driver status and the last
//! Quick Drive. Kept in `~/.config/opentrainsim/menu-player` as lines of `key=value`.

use ruffle_core::external::Value;

use super::values::{integer, number, text};
use super::{Game, options};

const FILE: &str = "menu-player";

/// The kinds of favourites, as the file calls them.
const LOCO: &str = "favourite_loco";
const ROUTE: &str = "favourite_route";
pub const SCENARIO: &str = "favourite_scenario";

/// Lines in the order they were written; a favourite's key is there once for each.
#[derive(Default)]
pub struct Memory(Vec<(String, String)>);

impl Memory {
    pub fn load() -> Self {
        Self::parse(&options::read(FILE))
    }

    fn parse(text: &str) -> Self {
        let lines = text.lines().filter_map(|line| line.split_once('='));
        Self(lines.map(|(k, v)| (k.to_owned(), v.to_owned())).collect())
    }

    fn write(&self) -> String {
        let lines = self.0.iter();
        lines
            .map(|(key, value)| format!("{key}={value}\n"))
            .collect()
    }

    fn save(&self) {
        options::write(FILE, &self.write());
    }

    pub fn get(&self, wanted: &str) -> Option<&str> {
        let found = self.0.iter().find(|(key, _)| key == wanted)?;
        Some(&found.1)
    }

    /// Keeps the first line of `value` as the only one with this key.
    pub fn set(&mut self, key: &str, value: &str) {
        let value = value.lines().next().unwrap_or_default();
        if self.get(key) != Some(value) {
            self.0.retain(|(found, _)| found != key);
            self.0.push((key.to_owned(), value.to_owned()));
            self.save();
        }
    }

    pub fn is_favourite(&self, kind: &str, name: &str) -> bool {
        self.0
            .iter()
            .any(|(key, value)| key == kind && value == name)
    }

    fn flip(&mut self, kind: &str, name: &str) {
        if self.is_favourite(kind, name) {
            self.0.retain(|(key, value)| key != kind || value != name);
        } else if !name.is_empty() && !name.contains('\n') {
            self.0.push((kind.to_owned(), name.to_owned()));
        }
    }

    fn has_favourites(&self) -> bool {
        self.0.iter().any(|(key, _)| key.starts_with("favourite_"))
    }

    fn forget_favourites(&mut self) {
        self.0.retain(|(key, _)| !key.starts_with("favourite_"));
    }
}

impl Game {
    /// Answers a call about favourites and the like; `None` for any other.
    pub(super) fn remembered(&mut self, name: &str, args: &[Value]) -> Option<Value> {
        let first = text(args.first());
        let flip = |memory: &mut Memory, kind| {
            memory.flip(kind, first);
            memory.save();
            Value::Undefined
        };
        let index = |memory: &Memory, kind| number(memory.is_favourite(kind, first).into());
        Some(match name {
            "FlipLocoIsFavourite" => flip(&mut self.memory, LOCO),
            "FlipRouteIsFavourite" => flip(&mut self.memory, ROUTE),
            "FlipScenarioIsFavourite" => flip(&mut self.memory, SCENARIO),
            "GetLocoFavouriteIndex" => index(&self.memory, LOCO),
            "GetRouteFavouriteIndex" => index(&self.memory, ROUTE),
            "GetScenarioFavouriteIndex" => number(self.favourite_place(first)),
            "GetFavouritesExist" => self.memory.has_favourites().into(),
            "ResetFavourites" => {
                self.memory.forget_favourites();
                self.memory.save();
                Value::Undefined
            }
            "GetPlayerDriverStatus" => {
                let status = self.memory.get("status").unwrap_or_default();
                status.to_owned().into()
            }
            "SetPlayerDriverStatus" => {
                self.memory.set("status", first);
                Value::Undefined
            }
            "GetScenarioShowFilter" => {
                let filter = self.memory.get("scenario_filter");
                number(filter.and_then(|f| f.parse().ok()).unwrap_or(0))
            }
            "SetScenarioShowFilter" => {
                let filter = integer(args.first(), 0).to_string();
                self.memory.set("scenario_filter", &filter);
                Value::Undefined
            }
            _ => return None,
        })
    }

    /// Where a scenario comes among the favourites of the list last asked for, from 1; 0 if it is
    /// none of them. The movie stops at the first number that is missing.
    pub(super) fn favourite_place(&self, id: &str) -> usize {
        if !self.memory.is_favourite(SCENARIO, id) {
            return 0;
        }
        let place = self.listed.iter().position(|listed| listed == id);
        place.map_or(1, |place| place + 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn favourites_come_and_go() {
        let mut memory = Memory::parse("status=On time = always\n");
        memory.flip(LOCO, "Class 43");
        memory.flip(ROUTE, "Class 43");
        assert!(memory.is_favourite(LOCO, "Class 43"));
        memory.flip(LOCO, "Class 43");
        assert!(!memory.is_favourite(LOCO, "Class 43"));
        assert!(memory.has_favourites());
        let mut memory = Memory::parse(&memory.write());
        assert!(memory.is_favourite(ROUTE, "Class 43"));
        memory.forget_favourites();
        assert!(!memory.has_favourites());
        assert_eq!(memory.get("status"), Some("On time = always"));
    }
}

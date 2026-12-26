//! What Steam keeps about the player on this computer. It is only shown, never sent anywhere.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use super::keyvalues::{self, Value};

/// Train Simulator Classic's number on Steam.
const APP: &str = "24010";
/// What an account number is added to, to give the long form of a Steam ID.
const ID_BASE: u64 = 76_561_197_960_265_728;

/// One achievement of the game.
pub struct Achievement {
    pub name: String,
    pub description: String,
    pub hidden: bool,
    /// When it was unlocked, in seconds since 1970.
    pub unlocked: Option<u32>,
}

#[derive(Default)]
pub struct Steam {
    /// The name the player goes by.
    pub name: Option<String>,
    /// Their picture, if Steam has saved it.
    pub avatar: Option<PathBuf>,
    pub xp: u32,
    /// Miles driven with each locomotive, longest first.
    pub locos: Vec<(String, f32)>,
    /// Miles driven on each route, by the route's GUID in lower case.
    pub routes: HashMap<String, f32>,
    pub achievements: Vec<Achievement>,
}

impl Steam {
    /// The record of the account that last played. `game` is in Steam's `steamapps/common`.
    pub fn load(game: &Path) -> Self {
        let Some(steam) = game.ancestors().nth(3) else {
            return Self::default();
        };
        let stats = steam.join("appcache/stats");
        let Some((account, file)) = newest(&stats) else {
            return Self::default();
        };
        let read = |path: &Path| std::fs::read(path).ok().and_then(|b| keyvalues::binary(&b));
        let schema = read(&stats.join(format!("UserGameStatsSchema_{APP}.bin")));
        let (Some(schema), Some(user)) = (schema, read(&file)) else {
            return Self::default();
        };
        let mut record = Self::from_tables(&schema, &user);
        let id = (ID_BASE + u64::from(account)).to_string();
        record.name = std::fs::read_to_string(steam.join("config/loginusers.vdf"))
            .ok()
            .and_then(|text| keyvalues::text_field(&text, &id, "PersonaName").map(str::to_owned));
        record.avatar =
            Some(steam.join(format!("config/avatarcache/{id}.png"))).filter(|path| path.is_file());
        record
    }

    /// Joins the statistics' names, in the schema, to the player's values.
    fn from_tables(schema: &Value, user: &Value) -> Self {
        let mut record = Self::default();
        let stats = schema.entries().find_map(|(_, game)| game.get("stats"));
        let user = user.get("cache");
        for (id, stat) in stats.into_iter().flat_map(Value::entries) {
            let mine = user.and_then(|u| u.get(id));
            let data = mine.and_then(|m| m.get("data")).and_then(Value::number);
            if let Some(bits) = stat.get("bits") {
                for (bit, achievement) in bits.entries() {
                    let display = |key| achievement.get("display").and_then(|d| d.get(key));
                    let english = |key| {
                        let text = display(key).and_then(|t| t.get("english"));
                        text.and_then(Value::text).unwrap_or_default().to_owned()
                    };
                    let set = bit
                        .parse::<u32>()
                        .ok()
                        .is_some_and(|bit| bit < 32 && data.unwrap_or(0) & (1 << bit) != 0);
                    let time = mine
                        .and_then(|m| m.get("AchievementTimes"))
                        .and_then(|times| times.get(bit))
                        .and_then(Value::number);
                    record.achievements.push(Achievement {
                        name: english("name"),
                        description: english("desc"),
                        hidden: display("hidden").and_then(Value::number) == Some(1),
                        unlocked: set.then_some(time.unwrap_or(0)),
                    });
                }
                continue;
            }
            let (Some(name), Some(data)) = (stat.get("name").and_then(Value::text), data) else {
                continue;
            };
            record.count(name, data);
        }
        record.locos.sort_by(|a, b| b.1.total_cmp(&a.1));
        record
    }

    /// Takes one statistic, if it is one that is shown.
    fn count(&mut self, name: &str, data: u32) {
        if name == "experience" {
            self.xp = data;
            return;
        }
        // Distances are `loco.NAME.DistanceTravelled.UNIT` and `sce.GUID...`, stored as floats.
        let Some((subject, unit)) = name.split_once(".DistanceTravelled.") else {
            return;
        };
        let distance = f32::from_bits(data);
        let miles = if unit.eq_ignore_ascii_case("kilometers") {
            distance * 0.621_371
        } else {
            distance
        };
        if !miles.is_finite() || miles <= 0.0 {
            return;
        }
        if let Some(loco) = subject.strip_prefix("loco.") {
            match self.locos.iter_mut().find(|(known, _)| known == loco) {
                Some((_, total)) => *total += miles,
                None => self.locos.push((loco.to_owned(), miles)),
            }
        } else if let Some(route) = subject.strip_prefix("sce.") {
            *self.routes.entry(route.to_ascii_lowercase()).or_default() += miles;
        }
    }

    /// All the miles driven.
    // ASSUMPTION(Q113): the game's total is the sum over locomotives.
    pub fn miles(&self) -> f32 {
        self.locos.iter().map(|(_, miles)| miles).sum()
    }
}

/// The statistics file written last, and the number of its account.
fn newest(folder: &Path) -> Option<(u32, PathBuf)> {
    let suffix = format!("_{APP}.bin");
    std::fs::read_dir(folder)
        .ok()?
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let account = name.strip_prefix("UserGameStats_")?.strip_suffix(&suffix)?;
            let account = account.parse().ok()?;
            let written = entry.metadata().and_then(|m| m.modified());
            Some((
                written.unwrap_or(SystemTime::UNIX_EPOCH),
                account,
                entry.path(),
            ))
        })
        .max_by_key(|found| found.0)
        .map(|(_, account, path)| (account, path))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table<const N: usize>(entries: [(&str, Value); N]) -> Value {
        Value::Table(entries.map(|(k, v)| (k.to_owned(), v)).into())
    }

    fn named(name: &str) -> Value {
        table([("name", Value::Text(name.to_owned()))])
    }

    #[test]
    fn joins_names_to_values() {
        let english = |text: &str| table([("english", Value::Text(text.to_owned()))]);
        let achievement = table([("display", table([("name", english("First"))]))]);
        let stats = table([
            ("1", named("experience")),
            ("2", named("loco.Class 66.DistanceTravelled.Miles")),
            ("3", named("loco.Class 66.DistanceTravelled.Kilometers")),
            ("4", table([("bits", table([("5", achievement)]))])),
        ]);
        let schema = table([("24010", table([("stats", stats)]))]);
        let data = |number: u32| table([("data", Value::Number(number))]);
        let user = table([(
            "cache",
            table([
                ("1", data(36185)),
                ("2", data(10.0f32.to_bits())),
                ("3", data(100.0f32.to_bits())),
                ("4", data(1 << 5)),
            ]),
        )]);
        let record = Steam::from_tables(&schema, &user);
        assert_eq!(record.xp, 36185);
        assert_eq!(record.locos.len(), 1);
        assert!((record.miles() - 72.137).abs() < 0.01);
        assert_eq!(record.achievements[0].name, "First");
        assert_eq!(record.achievements[0].unlocked, Some(0));
    }
}

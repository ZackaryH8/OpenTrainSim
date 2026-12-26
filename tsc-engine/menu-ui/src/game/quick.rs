//! Quick Drive: a train of the player's choice from a spawn point.

use assets::Library;
use ruffle_core::external::Value;
use std::hash::{BuildHasher, Hasher, RandomState};
use std::path::Path;
use world::ConsistBlueprint;

use super::data::RouteEntry;
use super::fleet::Choice;
use super::memory::Memory;
use super::values::{index, integer, list, number, object};
use super::{Action, Game, pictures};

/// The weathers in the order the movie steps through them, by the viewer's names.
const WEATHERS: [&str; 7] = [
    "clear", "cloudy", "foggy", "rain", "storm", "overcast", "snow",
];
const SEASONS: [&str; 4] = ["spring", "summer", "autumn", "winter"];

/// What the player has picked for Quick Drive.
pub struct Selection {
    pub train: usize,
    pub route: usize,
    pub start: usize,
    /// Minutes after midnight.
    time: u32,
    season: usize,
    weather: usize,
    no_ai: bool,
}

impl Selection {
    /// The last one, as far as its train, route and start are still there.
    pub fn recall(memory: &Memory, routes: &[RouteEntry], trains: &[Choice]) -> Self {
        let number = |key| {
            memory
                .get(key)
                .and_then(|value| value.parse::<usize>().ok())
        };
        let route = memory
            .get("quick_route")
            .and_then(|id| routes.iter().position(|route| route.id == id));
        let start = route.and_then(|route| {
            let label = memory.get("quick_start")?;
            let mut starts = routes[route].starts.iter();
            starts.position(|start| start.label == label)
        });
        let train = memory.get("quick_train").and_then(|file| {
            let mut trains = trains.iter();
            trains.position(|train| train.file.display().to_string() == file)
        });
        Self {
            train: train.unwrap_or(0),
            route: route.unwrap_or(0),
            start: start.unwrap_or(0),
            time: number("quick_time").map_or(12 * 60, |time| (time % (24 * 60)) as u32),
            season: number("quick_season").unwrap_or(1).min(SEASONS.len() - 1),
            weather: number("quick_weather").unwrap_or(0).min(WEATHERS.len() - 1),
            no_ai: memory.get("quick_no_ai") == Some("true"),
        }
    }
}

/// A number below `count`, or 0 if that is none.
fn random(count: usize) -> usize {
    // The standard library seeds each of these anew.
    let seed = RandomState::new().build_hasher().finish();
    (seed % count.max(1) as u64) as usize
}

impl Game {
    /// Keeps the selection for the next run.
    fn keep_selection(&mut self) {
        let picked = &self.selection;
        let route = self.routes.get(picked.route);
        let start = route.and_then(|route| route.starts.get(picked.start));
        let train = self.trains.get(picked.train);
        let lines = [
            ("quick_route", route.map(|route| route.id.clone())),
            ("quick_start", start.map(|start| start.label.clone())),
            (
                "quick_train",
                train.map(|train| train.file.display().to_string()),
            ),
            ("quick_time", Some(picked.time.to_string())),
            ("quick_season", Some(picked.season.to_string())),
            ("quick_weather", Some(picked.weather.to_string())),
            ("quick_no_ai", Some(picked.no_ai.to_string())),
        ];
        for (key, value) in lines {
            if let Some(value) = value {
                self.memory.set(key, &value);
            }
        }
    }

    /// Picks any train, and any route that has a place to start.
    pub(super) fn randomise(&mut self) -> bool {
        let usable: Vec<_> = (0..self.routes.len())
            .filter(|&i| !self.routes[i].starts.is_empty())
            .collect();
        let Some(&route) = usable.get(random(usable.len())) else {
            return false;
        };
        self.selection.route = route;
        self.selection.start = random(self.routes[route].starts.len());
        self.selection.train = random(self.shipped);
        self.shipped > 0
    }

    pub(super) fn quick_drive(&mut self, name: &str, args: &[Value]) -> Value {
        if let Some(answer) = self.consist_editor(name, args) {
            return answer;
        }
        let first = args.first();
        match name {
            // The first argument is `root.<method>`, to call once the data is ready.
            "RequestLocoGroups"
            | "RequestConsists"
            | "RequestCustomConsists"
            | "RequestRoutes"
            | "RequestStartLocations"
            | "RequestEndLocations" => {
                if let Some(Value::String(method)) = first {
                    let method = method.strip_prefix("root.").unwrap_or(method);
                    self.replies.push(method.to_owned());
                }
                Value::Undefined
            }
            "GetLocoGroups" => self.loco_groups(),
            "GetConsists" => {
                let group = match first {
                    Some(Value::String(group)) => group.clone(),
                    _ => String::new(),
                };
                list(
                    (0..self.shipped)
                        .filter(|&i| self.trains[i].group.eq_ignore_ascii_case(&group))
                        .map(|i| Value::from(i.to_string())),
                )
            }
            "GetConsistInfo" => match index(first) {
                Some(i) if i < self.trains.len() => self.consist_info(i),
                _ => Value::Null,
            },
            "GetRoutes" => {
                let routes: Vec<_> = self
                    .routes
                    .iter()
                    .map(|route| {
                        object([
                            ("GUID", route.id.clone().into()),
                            ("Name", route.name.clone().into()),
                            ("ImagePath", pictures::route(&route.folder).into()),
                            ("FilterTags", number(0)),
                        ])
                    })
                    .collect();
                list(routes)
            }
            "GetStartLocations" => list(
                self.routes
                    .get(self.selection.route)
                    .into_iter()
                    .flat_map(|route| &route.starts)
                    .map(|start| Value::from(start.label.clone())),
            ),
            "GetEndLocations" => list(["Free drive".into()]),
            "GetLastSelectedConsist" => self.selection.train.to_string().into(),
            "SetLastSelectedConsist" => {
                if let Some(i) = index(first).filter(|&i| i < self.trains.len()) {
                    self.selection.train = i;
                }
                Value::Undefined
            }
            "GetLastSelectedRoute" => self
                .routes
                .get(self.selection.route)
                .map_or(Value::Null, |route| route.id.clone().into()),
            "SetLastSelectedRoute" => {
                if let Some(Value::String(id)) = first
                    && let Some(i) = self.routes.iter().position(|route| route.id == *id)
                    && i != self.selection.route
                {
                    self.selection.route = i;
                    self.selection.start = 0;
                }
                Value::Undefined
            }
            "GetLastSelectedStartLocation" => self
                .routes
                .get(self.selection.route)
                .and_then(|route| route.starts.get(self.selection.start))
                .map_or(Value::Null, |start| start.label.clone().into()),
            "SetLastSelectedStartLocation" => {
                if let Some(Value::String(label)) = first
                    && let Some(route) = self.routes.get(self.selection.route)
                    && let Some(i) = route.starts.iter().position(|start| start.label == *label)
                {
                    self.selection.start = i;
                }
                Value::Undefined
            }
            "GetLastSelectedEndLocation" => "Free drive".into(),
            "GetLastQuickDriveTime" => number(self.selection.time as usize),
            "SetLastQuickDriveTime" => {
                if let Some(Value::Number(minutes)) = first {
                    self.selection.time = minutes.rem_euclid(24.0 * 60.0) as u32;
                }
                Value::Undefined
            }
            "GetLastQuickDriveSeason" => number(self.selection.season),
            "SetLastQuickDriveSeason" => {
                let last = SEASONS.len() as i64 - 1;
                self.selection.season = integer(first, 1).clamp(0, last) as usize;
                Value::Undefined
            }
            "GetLastQuickDriveWeather" => number(self.selection.weather),
            "SetLastQuickDriveWeather" => {
                let last = WEATHERS.len() as i64 - 1;
                self.selection.weather = integer(first, 0).clamp(0, last) as usize;
                Value::Undefined
            }
            "GetLastQuickDriveNoAI" => self.selection.no_ai.into(),
            "SetLastQuickDriveNoAI" => {
                self.selection.no_ai = matches!(first, Some(Value::Bool(true)));
                Value::Undefined
            }
            "RandomiseSelection" => self.randomise().into(),
            "StartQuickDrive" => match self.viewer_arguments() {
                Some(arguments) => {
                    self.keep_selection();
                    self.action = Some(Action::Play(arguments));
                    true.into()
                }
                None => false.into(),
            },
            _ => Value::Undefined,
        }
    }

    fn viewer_arguments(&self) -> Option<Vec<String>> {
        let route = self.routes.get(self.selection.route)?;
        let start = route.starts.get(self.selection.start)?;
        let train = self.trains.get(self.selection.train)?;
        let time = self.selection.time;
        Some(vec![
            route.folder.display().to_string(),
            "--consist".into(),
            train.file.display().to_string(),
            "--scenario".into(),
            start.scenario.clone(),
            "--spawn".into(),
            start.spawn.to_string(),
            "--clock".into(),
            format!("{:02}:{:02}", time / 60, time % 60),
            "--season".into(),
            // The movie's seasons count from 0, spring first.
            SEASONS[self.selection.season].into(),
            "--weather".into(),
            WEATHERS[self.selection.weather].into(),
        ])
    }

    fn loco_groups(&mut self) -> Value {
        let groups: Vec<(String, usize)> = self
            .groups()
            .into_iter()
            .map(|i| (self.trains[i].group.clone(), i))
            .collect();
        let groups: Vec<_> = groups
            .into_iter()
            .map(|(name, i)| {
                object([
                    ("GroupName", name.into()),
                    ("ImagePath", self.train_image(i).into()),
                    ("FilterTags", number(self.trains[i].filters as usize)),
                ])
            })
            .collect();
        list(groups)
    }

    fn consist_info(&mut self, i: usize) -> Value {
        let image = self.train_image(i);
        let train = &self.trains[i];
        object([
            ("ConsistName", train.name.clone().into()),
            ("LocoGroupName", train.group.clone().into()),
            ("Author", "".into()),
            ("Country", "".into()),
            ("Type", number(0)),
            ("ImagePath", image.into()),
            ("IsCustom", (i >= self.shipped).into()),
            ("Mass", number(0)),
            ("Length", number(0)),
            ("Size", number(0)),
            ("locoXML", "".into()),
        ])
    }

    /// The picture a pack has of the engine of a train, or nothing.
    pub(super) fn train_image(&mut self, i: usize) -> String {
        let library = &self.library;
        let train = &self.trains[i];
        self.images
            .entry(i)
            .or_insert_with(|| {
                // Without any picture the movie would wait for one for ever.
                let found = engine(library, &train.file).or_else(pictures::blank);
                found.unwrap_or_default()
            })
            .clone()
    }
}

fn engine(library: &Library, consist: &Path) -> Option<String> {
    let consist = ConsistBlueprint::read(&assets::read_file(consist).ok()?).ok()?;
    let driver = consist.entries.get(consist.driving_engine)?;
    pictures::vehicle(library, &driver.blueprint)
}

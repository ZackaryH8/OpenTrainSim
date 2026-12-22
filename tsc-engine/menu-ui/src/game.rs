//! Answers the calls the menu movies make, from the installed routes and trains.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use assets::Library;
use ruffle_core::external::Value;
use world::{ConsistBlueprint, Route, Scenario};

#[path = "../../crates/viewer/src/fleet.rs"]
#[allow(dead_code)]
mod fleet;

/// A place in a scenario to start a train.
struct Start {
    label: String,
    scenario: String,
    spawn: usize,
}

struct RouteEntry {
    id: String,
    name: String,
    folder: PathBuf,
    starts: Vec<Start>,
}

/// What the player has picked.
struct Selection {
    train: usize,
    route: usize,
    start: usize,
    /// Minutes after midnight.
    time: u32,
    season: f64,
    weather: f64,
    no_ai: bool,
}

/// What the movie asked the program to do.
pub enum Action {
    /// Run the viewer with these arguments.
    Play(Vec<String>),
    Quit,
}

pub struct Game {
    library: Library,
    routes: Vec<RouteEntry>,
    trains: Vec<fleet::Choice>,
    images: HashMap<usize, String>,
    selection: Selection,
    /// Methods of the movie's root to call, to say that a request is ready.
    pub replies: Vec<String>,
    pub action: Option<Action>,
    /// Calls already reported as unanswered.
    unanswered: std::collections::BTreeSet<String>,
}

impl Game {
    pub fn new(game: &Path) -> Self {
        let library = Library::new(game.join("Assets"));
        // Steam engines have no physics yet.
        let trains = fleet::list(&library, &["Steam"]);
        let routes = routes(&game.join("Content/Routes"));
        println!("{} routes, {} trains", routes.len(), trains.len());
        Self {
            library,
            routes,
            trains,
            images: HashMap::new(),
            selection: Selection {
                train: 0,
                route: 0,
                start: 0,
                time: 12 * 60,
                season: 1.0,
                weather: 0.0,
                no_ai: false,
            },
            replies: Vec::new(),
            action: None,
            unanswered: Default::default(),
        }
    }

    pub fn call(&mut self, name: &str, args: &[Value]) -> Value {
        if let Some(name) = name.strip_prefix("QuickDriveInterface::") {
            return self.quick_drive(name, args);
        }
        match name {
            "GetTSALandingSeen" | "GetHasDriven" | "GetHasClickedEngineDriver" => true.into(),
            "HasRegistered" | "DTL_IsLoggedIn" | "DTL_IsEnabled" | "IsWeGameBuild" => false.into(),
            "GetLanguage" => "en".into(),
            "GetRouteAssets" => self.route_assets(args),
            "GetDLCIDFromRouteGUID" => number(0),
            "GetPlayerDetails" => list([0, 0, 0, 0, 1].map(number)),
            "GetXPForLevel" => number(match args.first() {
                Some(Value::Number(level)) => *level as usize * 1000,
                _ => 0,
            }),
            "GetNewsStoryCount" | "GetFriendsCount" => number(0),
            "SearchScenarios"
            | "QueryScenarios"
            | "GetFrontPageDLCNew"
            | "GetFrontPagePromotedDLC"
            | "SteamWorkshop::GetCustomSelected" => list([]),
            "SteamWorkshop::GetCustomTagMax" => number(0),
            "GetScenarioDetails" => object([]),
            // Without the game's string tables, the key is shown as words.
            "GetLocalisedString" => match args.first() {
                Some(Value::String(key)) => words(key).into(),
                _ => "".into(),
            },
            "GetDynamicString" => match args {
                [_, Value::Number(page), Value::Number(pages)] => {
                    format!("Page {page} of {pages}").into()
                }
                _ => "".into(),
            },
            "GetBackgroundImagePath" => "../textures/frontend/background.jpg".into(),
            "GetDirMod" => "".into(),
            "QuitGame" => {
                self.action = Some(Action::Quit);
                Value::Undefined
            }
            _ => {
                if !name.starts_with("Telemetry") && self.unanswered.insert(name.to_owned()) {
                    println!("not answered: {name}");
                }
                Value::Undefined
            }
        }
    }

    fn quick_drive(&mut self, name: &str, args: &[Value]) -> Value {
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
                    (0..self.trains.len())
                        .filter(|&i| self.trains[i].group.eq_ignore_ascii_case(&group))
                        .map(|i| Value::from(i.to_string())),
                )
            }
            "GetCustomConsists" => list([]),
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
                            ("ImagePath", route_image(&route.folder).into()),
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
            "GetLastQuickDriveSeason" => self.selection.season.into(),
            "SetLastQuickDriveSeason" => {
                if let Some(Value::Number(season)) = first {
                    self.selection.season = *season;
                }
                Value::Undefined
            }
            "GetLastQuickDriveWeather" => self.selection.weather.into(),
            "SetLastQuickDriveWeather" => {
                if let Some(Value::Number(weather)) = first {
                    self.selection.weather = *weather;
                }
                Value::Undefined
            }
            "GetLastQuickDriveNoAI" => self.selection.no_ai.into(),
            "SetLastQuickDriveNoAI" => {
                self.selection.no_ai = matches!(first, Some(Value::Bool(true)));
                Value::Undefined
            }
            "RandomiseSelection" => true.into(),
            "StartQuickDrive" => match self.viewer_arguments() {
                Some(arguments) => {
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
        ])
    }

    fn route_assets(&self, args: &[Value]) -> Value {
        let Some(Value::String(id)) = args.first() else {
            return Value::Null;
        };
        self.routes
            .iter()
            .find(|route| route.id == *id)
            .map_or(Value::Null, |route| {
                object([
                    ("routeName", route.name.clone().into()),
                    ("routeThumb", route_image(&route.folder).into()),
                    ("routeXML", "".into()),
                ])
            })
    }

    fn loco_groups(&mut self) -> Value {
        let mut groups: Vec<(String, usize)> = Vec::new();
        for (i, train) in self.trains.iter().enumerate() {
            // `fleet::list` sorts by group.
            if !groups
                .last()
                .is_some_and(|(name, _)| name.eq_ignore_ascii_case(&train.group))
            {
                groups.push((train.group.clone(), i));
            }
        }
        let groups: Vec<_> = groups
            .into_iter()
            .map(|(name, i)| {
                object([
                    ("GroupName", name.into()),
                    ("ImagePath", self.train_image(i).into()),
                    ("FilterTags", number(0)),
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
            ("IsCustom", false.into()),
            ("Mass", number(0)),
            ("Length", number(0)),
            ("Size", number(0)),
            ("locoXML", "".into()),
        ])
    }

    /// The picture a pack has of the engine of a train, or nothing.
    fn train_image(&mut self, i: usize) -> String {
        let library = &self.library;
        let train = &self.trains[i];
        self.images
            .entry(i)
            .or_insert_with(|| engine_image(library, &train.file).unwrap_or_default())
            .clone()
    }
}

fn engine_image(library: &Library, consist: &Path) -> Option<String> {
    let consist = ConsistBlueprint::read(&std::fs::read(consist).ok()?).ok()?;
    let driver = consist.entries.get(consist.driving_engine)?;
    let id = &driver.blueprint;
    let file = library.find_blueprint(&id.provider, &id.product, &id.path)?;
    file.ancestors().skip(1).take(3).find_map(|folder| {
        let image = assets::find_ignoring_case(folder, "LocoInformation/image.png")?;
        Some(image.display().to_string())
    })
}

fn route_image(folder: &Path) -> String {
    assets::find_ignoring_case(folder, "RouteInformation/image.png")
        .map(|path| path.display().to_string())
        .unwrap_or_default()
}

/// The routes that have somewhere to start a train, by name.
fn routes(folder: &Path) -> Vec<RouteEntry> {
    let mut found = Vec::new();
    for folder in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let folder = folder.path();
        let Ok(route) = Route::open(&folder) else {
            continue;
        };
        let mut starts = Vec::new();
        for scenario in route.scenarios().unwrap_or_default() {
            let Some(file_name) = scenario.file_name() else {
                continue;
            };
            let file_name = file_name.to_string_lossy().into_owned();
            let Ok(scenario) = Scenario::open(&scenario) else {
                continue;
            };
            let name = scenario.properties.name.any();
            for (spawn, point) in scenario.network.spawn_points.iter().enumerate() {
                starts.push(Start {
                    label: format!("{} ({name})", point.name),
                    scenario: file_name.clone(),
                    spawn,
                });
            }
        }
        if starts.is_empty() {
            continue;
        }
        starts.sort_by(|a, b| a.label.cmp(&b.label));
        found.push(RouteEntry {
            id: folder
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            name: route.properties.name.any().to_owned(),
            folder,
            starts,
        });
    }
    found.sort_by(|a, b| a.name.cmp(&b.name));
    found
}

/// `START_HERE` as `Start Here`.
fn words(key: &str) -> String {
    let words: Vec<String> = key
        .split(['_', ' '])
        .filter(|word| !word.is_empty())
        .map(|word| {
            let mut chars = word.chars();
            let first = chars.next().map(|c| c.to_ascii_uppercase()).into_iter();
            first.chain(chars.map(|c| c.to_ascii_lowercase())).collect()
        })
        .collect();
    words.join(" ")
}

fn number(n: usize) -> Value {
    Value::Number(n as f64)
}

fn index(value: Option<&Value>) -> Option<usize> {
    match value {
        Some(Value::String(text)) => text.parse().ok(),
        _ => None,
    }
}

fn list(values: impl IntoIterator<Item = Value>) -> Value {
    Value::List(values.into_iter().collect())
}

fn object<const N: usize>(fields: [(&str, Value); N]) -> Value {
    Value::Object(BTreeMap::from(
        fields.map(|(name, value)| (name.to_owned(), value)),
    ))
}

//! The installed routes, scenarios and trains, read on other threads so that the window never
//! waits for the disk.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;

use assets::Library;
use world::{BlueprintId, ConsistBlueprint, Route, Scenario, SpawnPoint};

use crate::fleet::{self, Choice};

#[derive(Debug, Clone)]
pub struct RouteItem {
    pub folder: PathBuf,
    pub name: String,
    /// Whether it has loose scenarios, without which there is nowhere to start.
    pub scenarios: bool,
}

/// Which tab of the drive screen lists a scenario, from its `ScenarioClass`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Kind {
    Career,
    #[default]
    Standard,
    FreeRoam,
    /// Made by Quick Drive from a template.
    QuickDrive,
    /// Tutorial, relay and unknown classes: on no tab.
    Hidden,
}

impl Kind {
    /// Timetable scenarios go with Standard.
    pub fn from_class(class: &str) -> Self {
        match class {
            "eCareerScenarioClass" => Self::Career,
            "eStandardScenarioClass" | "eTimetableScenarioClass" => Self::Standard,
            "eFreeRoamScenarioClass" => Self::FreeRoam,
            "eTemplateScenarioClass" => Self::QuickDrive,
            _ => Self::Hidden,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ScenarioItem {
    pub folder: PathBuf,
    pub name: String,
    pub kind: Kind,
    /// Seconds since midnight.
    pub start_time: f32,
    /// Such as `SEASON_SUMMER`.
    pub season: String,
    /// The service name of the train placed for the player, if there is one. Empty if it
    /// has no name.
    pub player: Option<String>,
    pub spawns: Vec<SpawnPoint>,
    pub description: String,
    /// What the scenario expects the drive to take; 0 if it does not say.
    pub minutes: i32,
    /// The engine of the player's train, as the menu names it; empty if not listed.
    pub engine_name: String,
    pub engine: Option<BlueprintId>,
}

impl ScenarioItem {
    /// How many ways it can be started: its own train, if it has one, then each spawn point.
    pub fn starts(&self) -> usize {
        usize::from(self.player.is_some()) + self.spawns.len()
    }
}

enum Found {
    Routes(Vec<RouteItem>),
    Trains(Vec<Choice>),
    Scenarios(PathBuf, Vec<ScenarioItem>),
}

pub struct Catalog {
    /// `None` while still being read.
    pub routes: Option<Vec<RouteItem>>,
    pub trains: Option<Vec<Choice>>,
    /// By route folder; `None` while still being read.
    scenarios: HashMap<PathBuf, Option<Vec<ScenarioItem>>>,
    sender: Sender<Found>,
    found: Receiver<Found>,
    waiting: usize,
}

impl Catalog {
    /// Starts reading the routes and trains of the game in `game`.
    pub fn open(game: &Path) -> Self {
        let (sender, found) = channel();
        let routes = game.join("Content/Routes");
        let to = sender.clone();
        thread::spawn(move || {
            let _ = to.send(Found::Routes(read_routes(&routes)));
        });
        let assets = game.join("Assets");
        let to = sender.clone();
        thread::spawn(move || {
            // ASSUMPTION(Q24): steam engines have no physics yet, so they are not offered.
            let trains = fleet::list(&Library::new(assets), &["Steam"]);
            let _ = to.send(Found::Trains(trains));
        });
        Self {
            routes: None,
            trains: None,
            scenarios: HashMap::new(),
            sender,
            found,
            waiting: 2,
        }
    }

    pub fn busy(&self) -> bool {
        self.waiting > 0
    }

    /// Takes what has arrived. True if anything did.
    pub fn poll(&mut self) -> bool {
        let mut any = false;
        while let Ok(found) = self.found.try_recv() {
            self.take(found);
            any = true;
        }
        any
    }

    /// Waits for everything asked for.
    pub fn wait(&mut self) {
        while self.waiting > 0 {
            let Ok(found) = self.found.recv() else { break };
            self.take(found);
        }
    }

    fn take(&mut self, found: Found) {
        self.waiting = self.waiting.saturating_sub(1);
        match found {
            Found::Routes(routes) => self.routes = Some(routes),
            Found::Trains(trains) => self.trains = Some(trains),
            Found::Scenarios(route, scenarios) => {
                self.scenarios.insert(route, Some(scenarios));
            }
        }
    }

    /// The scenarios of the route in `folder`, asking for them the first time.
    pub fn scenarios(&mut self, folder: &Path) -> Option<&[ScenarioItem]> {
        if !self.scenarios.contains_key(folder) {
            self.scenarios.insert(folder.to_owned(), None);
            self.waiting += 1;
            let (to, folder) = (self.sender.clone(), folder.to_owned());
            thread::spawn(move || {
                let scenarios = read_scenarios(&folder);
                let _ = to.send(Found::Scenarios(folder, scenarios));
            });
        }
        self.scenarios.get(folder)?.as_deref()
    }

    /// Asks for the scenarios of every route, so a tab can tell which routes have any.
    pub fn scenarios_of_all(&mut self) {
        let folders: Vec<PathBuf> = self
            .routes
            .iter()
            .flatten()
            .filter(|route| route.scenarios)
            .map(|route| route.folder.clone())
            .collect();
        for folder in folders {
            self.scenarios(&folder);
        }
    }

    /// [`scenarios`](Self::scenarios) without asking.
    pub fn known_scenarios(&self, folder: &Path) -> Option<&[ScenarioItem]> {
        self.scenarios.get(folder)?.as_deref()
    }
}

/// Routes with scenarios first, each part by name.
fn read_routes(folder: &Path) -> Vec<RouteItem> {
    let mut found: Vec<_> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let folder = entry.path();
            let route = Route::open(&folder).ok()?;
            Some(RouteItem {
                name: route.properties.name.any().to_owned(),
                scenarios: route.scenarios().is_ok_and(|found| !found.is_empty()),
                folder,
            })
        })
        .collect();
    found.sort_by_key(|route| (!route.scenarios, route.name.to_lowercase()));
    found
}

/// The scenarios that have a train to drive or somewhere to put one, by name.
pub fn read_scenarios(route: &Path) -> Vec<ScenarioItem> {
    let folders = Route::open(route)
        .and_then(|route| route.scenarios())
        .unwrap_or_default();
    let mut found: Vec<_> = folders
        .into_iter()
        .filter_map(|folder| {
            let scenario = Scenario::open(&folder).ok()?;
            let player = scenario
                .player()
                .and_then(|consist| consist.driver.as_ref())
                .map(|driver| driver.service.any().to_owned());
            let spawns = scenario.network.spawn_points;
            let properties = &scenario.properties;
            let listed = properties.trains.iter().find(|train| train.player);
            (player.is_some() || !spawns.is_empty()).then(|| ScenarioItem {
                folder,
                player,
                kind: Kind::from_class(&scenario.properties.class),
                name: properties.name.any().to_owned(),
                start_time: properties.start_time,
                season: properties.season.clone(),
                description: properties.description.any().trim().to_owned(),
                minutes: properties.duration_minutes,
                engine_name: listed.map_or_else(String::new, |train| {
                    train.engine_name.any().trim().to_owned()
                }),
                engine: listed.and_then(|train| train.engine.clone()),
                spawns,
            })
        })
        .collect();
    found.sort_by_key(|scenario| scenario.name.to_lowercase());
    found
}

/// The picture a pack has of the engine of a train.
pub fn engine_picture(library: &Library, consist: &Path) -> Option<PathBuf> {
    let consist = ConsistBlueprint::read(&assets::read_file(consist).ok()?).ok()?;
    blueprint_picture(
        library,
        &consist.entries.get(consist.driving_engine)?.blueprint,
    )
}

/// The `LocoInformation/image.png` near a vehicle's blueprint.
pub fn blueprint_picture(library: &Library, id: &BlueprintId) -> Option<PathBuf> {
    let file = library.find_blueprint(&id.provider, &id.product, &id.path)?;
    file.ancestors()
        .skip(1)
        .take(3)
        .find_map(|folder| assets::find_ignoring_case(folder, "LocoInformation/image.png"))
}

pub fn route_picture(folder: &Path) -> Option<PathBuf> {
    assets::find_file(folder, "RouteInformation/image.png")
}

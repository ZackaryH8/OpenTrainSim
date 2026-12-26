//! Answers the calls the menu movies make, from the installed routes and trains.

mod achievements;
mod build;
mod collection;
mod consists;
mod data;
mod extras;
mod memory;
mod options;
mod outside;
mod pictures;
mod previews;
mod profile;
mod quick;
mod scenarios;
mod strings;
mod system;
mod values;

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use assets::Library;
use ruffle_core::external::Value;

use data::RouteEntry;
use quick::Selection;
use values::object;

#[path = "../../../crates/viewer/src/fleet.rs"]
#[allow(dead_code)]
mod fleet;

/// What the movie asked the program to do.
pub enum Action {
    /// Run the viewer with these arguments.
    Play(Vec<String>),
    Quit,
}

pub struct Game {
    library: Library,
    /// The game's folder.
    folder: PathBuf,
    routes: Vec<RouteEntry>,
    /// The trains of the packs, then the player's own.
    trains: Vec<fleet::Choice>,
    /// How many of them are of the packs.
    shipped: usize,
    vehicles: consists::Vehicles,
    pub previews: previews::Previews,
    images: HashMap<usize, String>,
    /// The game's text by key.
    pub strings: HashMap<String, String>,
    options: options::Options,
    memory: memory::Memory,
    /// The favourite scenarios of the list last asked for.
    listed: Vec<String>,
    profile: profile::Profile,
    selection: Selection,
    /// Methods of the movie's root to call, to say that a request is ready.
    pub replies: Vec<String>,
    /// Methods to call of whichever screen has them.
    pub screen_replies: Vec<String>,
    pub action: Option<Action>,
    /// Calls already reported as unanswered.
    unanswered: std::collections::BTreeSet<String>,
}

impl Game {
    pub fn new(game: &Path) -> Self {
        let memory = memory::Memory::load();
        let library = Library::new(game.join("Assets"));
        // Steam engines have no physics yet.
        let mut trains = fleet::list(&library, &["Steam"]);
        let shipped = trains.len();
        trains.extend(consists::own());
        let routes = data::routes(&game.join("Content/Routes"));
        println!("{} routes, {} trains", routes.len(), trains.len());
        let placed = routes.iter().flat_map(|route| &route.scenarios);
        let mut engines: Vec<_> = placed
            .filter_map(|scenario| scenario.train.as_ref()?.engine.clone())
            .collect();
        engines.dedup();
        let folders = routes.iter().map(|route| route.folder.clone()).collect();
        pictures::prepare(game.join("Assets"), engines, folders);
        let selection = Selection::recall(&memory, &routes, &trains);
        Self {
            library,
            folder: game.to_owned(),
            routes,
            trains,
            shipped,
            vehicles: Default::default(),
            previews: Default::default(),
            images: HashMap::new(),
            strings: strings::read(game),
            options: options::Options::load(game),
            listed: Vec::new(),
            profile: profile::Profile::load(game),
            selection,
            memory,
            replies: Vec::new(),
            screen_replies: Vec::new(),
            action: None,
            unanswered: Default::default(),
        }
    }

    pub fn call(&mut self, name: &str, args: &[Value]) -> Value {
        if let Some(name) = name.strip_prefix("QuickDriveInterface::") {
            return self.quick_drive(name, args);
        }
        let answer = self
            .extras(name, args)
            .or_else(|| self.remembered(name, args))
            .or_else(|| self.scenarios(name, args))
            .or_else(|| self.build(name, args))
            .or_else(|| self.collection(name, args))
            .or_else(|| self.player(name, args))
            .or_else(|| self.outside(name, args))
            .or_else(|| self.previews(name, args))
            .or_else(|| self.system(name, args));
        if let Some(answer) = answer {
            return answer;
        }
        match name {
            "GetRouteAssets" => self.route_assets(args),
            "GetBackgroundImagePath" => pictures::blank().unwrap_or_default().into(),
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
                    ("routeThumb", pictures::route(&route.folder).into()),
                    ("routeXML", "".into()),
                ])
            })
    }
}

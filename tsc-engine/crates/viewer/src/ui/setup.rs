//! Choosing what to drive, laid out like the game's drive screen: tabs for Quick Drive and the
//! scenario classes, a route, then a start or scenario, then the train or what the scenario
//! gives you, with the time of day and season under them.

mod lines;
mod view;

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use winit::keyboard::KeyCode;
use world::SpawnPoint;

use super::catalog::{Catalog, Kind, ScenarioItem};
use super::settings::Settings;
use crate::fleet::tag;
use lines::Line;

pub const ROUTES: usize = 0;
const STARTS: usize = 1;
const TRAINS: usize = 2;

/// Minutes the time buttons move by.
const STEP: u32 = 30;
const SEASONS: [(&str, &str); 4] = [
    ("SEASON_SPRING", "Spring"),
    ("SEASON_SUMMER", "Summer"),
    ("SEASON_AUTUMN", "Autumn"),
    ("SEASON_WINTER", "Winter"),
];

/// The tabs of the drive screen, in the original's order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    QuickDrive,
    Career,
    Standard,
    FreeRoam,
}

impl Tab {
    pub const ALL: [Tab; 4] = [Tab::QuickDrive, Tab::Career, Tab::Standard, Tab::FreeRoam];

    pub fn label(self) -> &'static str {
        match self {
            Tab::QuickDrive => "Quick Drive",
            Tab::Career => "Career",
            Tab::Standard => "Standard",
            Tab::FreeRoam => "Free Roam",
        }
    }

    fn kind(self) -> Kind {
        match self {
            Tab::QuickDrive => Kind::QuickDrive,
            Tab::Career => Kind::Career,
            Tab::Standard => Kind::Standard,
            Tab::FreeRoam => Kind::FreeRoam,
        }
    }
}

/// The train filters, as on the original's loco screen: type, continent and era.
const FILTERS: [(&str, &[(&str, u32)]); 3] = [
    (
        "All types",
        &[("Diesel", tag::DIESEL), ("Electric", tag::ELECTRIC)],
    ),
    (
        "All continents",
        &[
            ("Africa", tag::AFRICA),
            ("Asia", tag::ASIA),
            ("Australia", tag::AUSTRALIA),
            ("Europe", tag::EUROPE),
            ("North America", tag::NORTH_AMERICA),
            ("South America", tag::SOUTH_AMERICA),
            ("Other", tag::OTHER),
        ],
    ),
    (
        "All eras",
        &[
            ("Historic", tag::HISTORIC),
            ("Heritage", tag::HERITAGE),
            ("Modern", tag::MODERN),
        ],
    ),
];

/// What the scenario list is sorted by: the original's column headers (name, driver's loco,
/// duration), and the start time, which its list also shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortBy {
    Name,
    Train,
    Duration,
    Time,
}

impl SortBy {
    const ALL: [SortBy; 4] = [SortBy::Name, SortBy::Train, SortBy::Duration, SortBy::Time];

    fn label(self) -> &'static str {
        match self {
            SortBy::Name => "Name",
            SortBy::Train => "Train",
            SortBy::Duration => "Duration",
            SortBy::Time => "Start time",
        }
    }
}

/// Which train is driven, and from where.
#[derive(Debug, Clone)]
pub enum From {
    /// A train of the player's choice, put on a spawn point.
    Spawn { spawn: SpawnPoint, train: PathBuf },
    /// The train the scenario has placed.
    Placed,
    /// As the player saved it.
    Saved,
}

/// Everything needed to start a drive.
#[derive(Debug, Clone)]
pub struct Start {
    pub route: PathBuf,
    pub scenario: PathBuf,
    pub from: From,
    /// Seconds since midnight; `None` for the scenario's.
    pub time: Option<u32>,
    /// `SEASON_...`; `None` for the scenario's.
    pub season: Option<&'static str>,
}

#[derive(Default)]
struct Column {
    search: String,
    /// The number of the picked item.
    picked: Option<usize>,
    /// The first line shown.
    scroll: usize,
    /// Scroll the picked line into view when next drawn.
    reveal: bool,
    /// Lines that fit, as last drawn.
    visible: usize,
}

pub struct Setup {
    tab: Tab,
    /// What is picked of each of [`FILTERS`]; `None` is all.
    filters: [Option<usize>; 3],
    /// Trains from Z to A.
    trains_descending: bool,
    /// The loco group whose trains are listed, lower case.
    open_group: Option<String>,
    sort: SortBy,
    scenarios_descending: bool,
    columns: [Column; 3],
    focus: usize,
    /// Minutes after midnight.
    time: Option<u32>,
    season: Option<usize>,
    /// Pictures found for a train's file, so the disk is not read every frame.
    faces: HashMap<PathBuf, Option<PathBuf>>,
    /// Whether a scenario's engine blueprint is installed, by its id.
    installed: HashMap<PathBuf, bool>,
    /// Why the last start failed.
    pub message: String,
}

impl Setup {
    pub fn new() -> Self {
        let mut columns: [Column; 3] = Default::default();
        for column in &mut columns {
            column.reveal = true;
        }
        Self {
            tab: Tab::QuickDrive,
            filters: [None; 3],
            trains_descending: false,
            open_group: None,
            sort: SortBy::Name,
            scenarios_descending: false,
            columns,
            focus: TRAINS,
            time: None,
            season: None,
            faces: HashMap::new(),
            installed: HashMap::new(),
            message: String::new(),
        }
    }

    /// Shows another tab: its own scenarios, with the start picked afresh.
    pub fn set_tab(&mut self, tab: Tab, catalog: &mut Catalog) {
        if tab == self.tab {
            return;
        }
        self.tab = tab;
        self.message.clear();
        self.columns[STARTS] = Column {
            reveal: true,
            ..Column::default()
        };
        self.focus = STARTS;
        catalog.scenarios_of_all();
    }

    /// Steps one of the train [`FILTERS`] through all and each of its values.
    pub fn change_filter(&mut self, filter: usize, step: i32) {
        let count = FILTERS[filter].1.len();
        let at = self.filters[filter].unwrap_or(count) as i32;
        let at = (at + step).rem_euclid(count as i32 + 1) as usize;
        self.filters[filter] = (at < count).then_some(at);
        self.columns[TRAINS].scroll = 0;
    }

    pub fn flip_trains(&mut self) {
        self.trains_descending = !self.trains_descending;
        self.columns[TRAINS].reveal = true;
    }

    pub fn change_sort(&mut self, step: i32) {
        let at = SortBy::ALL
            .iter()
            .position(|&s| s == self.sort)
            .unwrap_or(0) as i32;
        self.sort = SortBy::ALL[(at + step).rem_euclid(SortBy::ALL.len() as i32) as usize];
        self.columns[STARTS].reveal = true;
    }

    pub fn flip_scenarios(&mut self) {
        self.scenarios_descending = !self.scenarios_descending;
        self.columns[STARTS].reveal = true;
    }

    /// Opens the loco group of train `id`, or closes it if it is open. A group of one train
    /// picks it.
    pub fn toggle_group(&mut self, id: usize, catalog: &Catalog) {
        let Some(trains) = &catalog.trains else {
            return;
        };
        let Some(group) = trains.get(id).map(|train| train.group.to_lowercase()) else {
            return;
        };
        self.focus = TRAINS;
        if self.open_group.as_deref() == Some(group.as_str()) {
            self.open_group = None;
            return;
        }
        let members = self.train_order(catalog).unwrap_or_default();
        let members: Vec<usize> = members
            .into_iter()
            .filter(|&at| trains[at].group.to_lowercase() == group)
            .collect();
        if let [only] = members[..] {
            self.pick(TRAINS, only);
        }
        self.open_group = Some(group);
    }

    /// The scenarios of the tab on `route`, in the catalog's order.
    fn on_tab<'a>(&self, catalog: &'a Catalog, route: &Path) -> Option<Vec<&'a ScenarioItem>> {
        let kind = self.tab.kind();
        Some(
            catalog
                .known_scenarios(route)?
                .iter()
                .filter(|scenario| scenario.kind == kind)
                .collect(),
        )
    }

    /// The trains in view, as indices into the catalog, in the order shown.
    fn train_order(&self, catalog: &Catalog) -> Option<Vec<usize>> {
        let trains = catalog.trains.as_ref()?;
        let wanted = FILTERS
            .iter()
            .zip(self.filters)
            .filter_map(|((_, values), picked)| Some(values[picked?].1));
        let mut order: Vec<usize> = (0..trains.len())
            .filter(|&at| wanted.clone().all(|bit| trains[at].filters & bit != 0))
            .collect();
        if self.trains_descending {
            order.reverse();
        }
        Some(order)
    }

    /// The route picked, and the scenario and which of its starts the start column has picked.
    fn picked_start<'a>(
        &self,
        catalog: &'a Catalog,
    ) -> Option<(&'a super::catalog::RouteItem, &'a ScenarioItem, usize)> {
        let route = catalog.routes.as_ref()?.get(self.columns[ROUTES].picked?)?;
        let mut index = self.columns[STARTS].picked?;
        let scenario = self
            .on_tab(catalog, &route.folder)?
            .into_iter()
            .find(|scenario| {
                let here = index < scenario.starts();
                if !here {
                    index -= scenario.starts();
                }
                here
            })?;
        Some((route, scenario, index))
    }

    /// Whether the start picked lets the player choose the train: a spawn point, or nothing yet
    /// on Quick Drive.
    fn chooses_train(&self, catalog: &Catalog) -> bool {
        match self.picked_start(catalog) {
            Some((_, scenario, index)) => scenario.player.is_none() || index > 0,
            None => self.tab == Tab::QuickDrive,
        }
    }

    /// Picks what was picked last time, or the first of each, once it has been read.
    pub fn choose_defaults(&mut self, catalog: &mut Catalog, settings: &Settings) {
        let Some(routes) = &catalog.routes else {
            return;
        };
        if self.columns[ROUTES].picked.is_none() && !routes.is_empty() {
            let last = routes.iter().position(|route| {
                route
                    .folder
                    .file_name()
                    .is_some_and(|name| name.eq_ignore_ascii_case(&settings.route))
            });
            self.columns[ROUTES].picked = Some(last.unwrap_or(0));
        }
        let kind = self.tab.kind();
        let folder = self.columns[ROUTES]
            .picked
            .and_then(|at| routes.get(at))
            .map(|route| route.folder.clone());
        if let Some(folder) = folder
            && let Some(scenarios) = catalog.scenarios(&folder)
            && self.columns[STARTS].picked.is_none()
        {
            let mut before = 0;
            let mut last = None;
            for scenario in scenarios.iter().filter(|scenario| scenario.kind == kind) {
                if scenario
                    .folder
                    .file_name()
                    .is_some_and(|name| name.to_string_lossy() == settings.start.0)
                    && settings.start.1 < scenario.starts()
                {
                    last = Some(before + settings.start.1);
                }
                before += scenario.starts();
            }
            if before > 0 {
                let first = self.lines(STARTS, catalog).and_then(|lines| {
                    lines.iter().find_map(|line| match line {
                        Line::Item { id, .. } => Some(*id),
                        _ => None,
                    })
                });
                self.columns[STARTS].picked = last.or(first).or(Some(0));
                self.columns[STARTS].reveal = true;
            }
        }
        if let Some(trains) = &catalog.trains
            && self.columns[TRAINS].picked.is_none()
            && !trains.is_empty()
        {
            let last = trains
                .iter()
                .position(|train| train.file == Path::new(&settings.train));
            let at = last.unwrap_or(0);
            self.columns[TRAINS].picked = Some(at);
            self.open_group = Some(trains[at].group.to_lowercase());
        }
    }

    /// Picks the route in `folder`.
    pub fn show_route(&mut self, folder: &Path, settings: &mut Settings) {
        if let Some(name) = folder.file_name() {
            settings.route = name.to_string_lossy().into_owned();
        }
        self.columns[ROUTES].picked = None;
        self.columns[STARTS].picked = None;
    }

    /// What Drive would start, if everything it needs is picked.
    pub fn start(&self, catalog: &Catalog) -> Option<Start> {
        let (route, scenario, index) = self.picked_start(catalog)?;
        let from = match &scenario.player {
            Some(_) if index == 0 => From::Placed,
            player => {
                let spawn = scenario.spawns.get(index - usize::from(player.is_some()))?;
                let train = catalog.trains.as_ref()?.get(self.columns[TRAINS].picked?)?;
                From::Spawn {
                    spawn: spawn.clone(),
                    train: train.file.clone(),
                }
            }
        };
        Some(Start {
            route: route.folder.clone(),
            scenario: scenario.folder.clone(),
            from,
            time: self.time.map(|minutes| minutes * 60),
            season: self.season.map(|season| SEASONS[season].0),
        })
    }

    /// The drive saved of the scenario picked, if there is one.
    pub fn saved(&self, catalog: &Catalog) -> Option<Start> {
        let (route, scenario, _) = self.picked_start(catalog)?;
        let file = crate::saved::file(&route.folder, &scenario.folder)?;
        file.is_file().then(|| Start {
            route: route.folder.clone(),
            scenario: scenario.folder.clone(),
            from: From::Saved,
            time: None,
            season: None,
        })
    }

    /// Keeps the choice for next time.
    pub fn remember(&self, catalog: &Catalog, start: &Start, settings: &mut Settings) {
        let name = |path: &Path| {
            path.file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned()
        };
        settings.route = name(&start.route);
        if let From::Spawn { train, .. } = &start.from {
            settings.train = train.to_string_lossy().into_owned();
        }
        let index = self.picked_start(catalog).map_or(0, |(_, _, index)| index);
        settings.start = (name(&start.scenario), index);
    }

    pub fn pick(&mut self, column: usize, id: usize) {
        self.focus = column;
        self.message.clear();
        if column == ROUTES && self.columns[ROUTES].picked != Some(id) {
            self.columns[STARTS] = Column {
                reveal: true,
                ..Column::default()
            };
        }
        self.columns[column].picked = Some(id);
    }

    pub fn focus(&mut self, column: usize) {
        self.focus = column;
    }

    /// The wheel over a column, in lines; positive goes down.
    pub fn scroll(&mut self, column: usize, lines: i32) {
        let column = &mut self.columns[column];
        column.scroll = column.scroll.saturating_add_signed(lines as isize);
    }

    pub fn change_time(&mut self, step: i32) {
        let steps = (24 * 60 / STEP) as i32;
        // One step either side of the clock is the scenario's own time.
        let at = self.time.map_or(steps, |minutes| (minutes / STEP) as i32);
        let at = (at + step).rem_euclid(steps + 1);
        self.time = (at < steps).then_some(at as u32 * STEP);
    }

    pub fn change_season(&mut self, step: i32) {
        let at = self.season.map_or(4, |season| season as i32);
        let at = (at + step).rem_euclid(5) as usize;
        self.season = (at < 4).then_some(at);
    }

    /// The columns the keys move between: the train list only while it is shown.
    fn columns_shown(&self, catalog: &Catalog) -> usize {
        if self.chooses_train(catalog) { 3 } else { 2 }
    }

    /// Typing searches the focused column; the arrows move in it and Tab changes column.
    /// Escape empties the search; false if there was nothing to empty.
    pub fn key(&mut self, key: KeyCode, text: Option<&str>, catalog: &Catalog) -> bool {
        let shown = self.columns_shown(catalog);
        if self.focus >= shown {
            self.focus = STARTS;
        }
        let lines = self.lines(self.focus, catalog).unwrap_or_default();
        let ids: Vec<usize> = lines
            .iter()
            .filter_map(|line| match line {
                Line::Item { id, .. } => Some(*id),
                _ => None,
            })
            .collect();
        let at = self.columns[self.focus]
            .picked
            .and_then(|picked| ids.iter().position(|&id| id == picked));
        let page = self.columns[self.focus].visible.max(2) - 1;
        let last = ids.len().saturating_sub(1);
        let to = match key {
            KeyCode::ArrowDown => Some(at.map_or(0, |at| (at + 1).min(last))),
            KeyCode::ArrowUp => Some(at.map_or(0, |at| at.saturating_sub(1))),
            KeyCode::PageDown => Some(at.map_or(0, |at| (at + page).min(last))),
            KeyCode::PageUp => Some(at.map_or(0, |at| at.saturating_sub(page))),
            KeyCode::Home => Some(0),
            KeyCode::End => Some(last),
            KeyCode::Tab | KeyCode::ArrowRight => {
                self.focus = (self.focus + 1) % shown;
                None
            }
            KeyCode::ArrowLeft => {
                self.focus = (self.focus + shown - 1) % shown;
                None
            }
            KeyCode::Escape => {
                let column = &mut self.columns[self.focus];
                let had = !column.search.is_empty();
                column.search.clear();
                column.reveal = true;
                return had;
            }
            KeyCode::Backspace => {
                let column = &mut self.columns[self.focus];
                column.search.pop();
                column.scroll = 0;
                None
            }
            _ => {
                let typed = text.unwrap_or_default();
                if !typed.is_empty() && !typed.chars().any(char::is_control) {
                    let column = &mut self.columns[self.focus];
                    column.search.push_str(typed);
                    column.scroll = 0;
                }
                None
            }
        };
        if let Some(&id) = to.and_then(|to| ids.get(to)) {
            self.pick(self.focus, id);
            self.columns[self.focus].reveal = true;
            if self.focus == TRAINS
                && let Some(train) = catalog.trains.as_ref().and_then(|t| t.get(id))
            {
                self.open_group = Some(train.group.to_lowercase());
            }
        }
        true
    }
}

/// What the list calls the train a scenario has placed.
fn own_train(scenario: &ScenarioItem) -> String {
    match (scenario.engine_name.as_str(), scenario.player.as_deref()) {
        ("", Some("") | None) => "Scenario's train".to_owned(),
        ("", Some(service)) => format!("Scenario's train: {service}"),
        (engine, _) => format!("Scenario's train: {engine}"),
    }
}

/// Seconds since midnight as `HH:MM`.
pub fn clock(seconds: u32) -> String {
    format!("{:02}:{:02}", seconds / 3600 % 24, seconds / 60 % 60)
}

/// A scenario's expected length, such as `1 h 05 min`; empty if it does not say.
fn duration(minutes: i32) -> String {
    match minutes {
        ..=0 => String::new(),
        1..60 => format!("{minutes} min"),
        _ => format!("{} h {:02} min", minutes / 60, minutes % 60),
    }
}

#[cfg(test)]
mod tests;

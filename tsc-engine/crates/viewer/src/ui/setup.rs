//! Choosing what to drive: a route, a place to start on it and a train, side by side, with the
//! time of day and season, as the game's Quick Drive offers them.

use std::path::{Path, PathBuf};

use assets::Library;
use render::Renderer;
use winit::keyboard::KeyCode;
use world::SpawnPoint;

use super::catalog::{Catalog, engine_picture, route_picture};
use super::draw::*;
use super::pictures::Pictures;
use super::settings::Settings;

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

/// Which train is driven, and from where.
#[derive(Debug, Clone)]
pub enum From {
    /// A train of the player's choice, put on a spawn point.
    Spawn { spawn: SpawnPoint, train: PathBuf },
    /// The train the scenario has placed, with the service's name.
    Placed { service: String },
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

/// A line of a column: a heading, or something to pick by its number.
#[derive(Debug, Clone, PartialEq)]
enum Line {
    Heading(String),
    Item {
        id: usize,
        name: String,
        note: String,
        dim: bool,
    },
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
    columns: [Column; 3],
    focus: usize,
    /// Minutes after midnight.
    time: Option<u32>,
    season: Option<usize>,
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
            columns,
            focus: TRAINS,
            time: None,
            season: None,
            message: String::new(),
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
            for scenario in scenarios {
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
                self.columns[STARTS].picked = Some(last.unwrap_or(0));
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
            self.columns[TRAINS].picked = Some(last.unwrap_or(0));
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

    /// What Drive would start, if all three are picked.
    pub fn start(&self, catalog: &Catalog) -> Option<Start> {
        let route = catalog.routes.as_ref()?.get(self.columns[ROUTES].picked?)?;
        let mut index = self.columns[STARTS].picked?;
        let scenario = catalog
            .known_scenarios(&route.folder)?
            .iter()
            .find(|scenario| {
                let here = index < scenario.starts();
                if !here {
                    index -= scenario.starts();
                }
                here
            })?;
        let from = match &scenario.player {
            Some(service) if index == 0 => From::Placed {
                service: service.clone(),
            },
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
        let mut index = self.columns[STARTS].picked.unwrap_or(0);
        for scenario in catalog.known_scenarios(&start.route).unwrap_or_default() {
            if index < scenario.starts() {
                break;
            }
            index -= scenario.starts();
        }
        settings.start = (name(&start.scenario), index);
    }

    /// The lines of a column that match its search; `None` while being read.
    fn lines(&self, column: usize, catalog: &Catalog) -> Option<Vec<Line>> {
        let wanted = self.columns[column].search.to_lowercase();
        let matches = |text: &str| text.to_lowercase().contains(&wanted);
        let mut lines = Vec::new();
        match column {
            ROUTES => {
                for (id, route) in catalog.routes.as_ref()?.iter().enumerate() {
                    if matches(&route.name) {
                        lines.push(Line::Item {
                            id,
                            name: route.name.clone(),
                            note: String::new(),
                            dim: !route.scenarios,
                        });
                    }
                }
            }
            STARTS => {
                let routes = catalog.routes.as_ref()?;
                let route = routes.get(self.columns[ROUTES].picked?)?;
                let mut id = 0;
                for scenario in catalog.known_scenarios(&route.folder)? {
                    let whole = matches(&scenario.name);
                    let placed = scenario.player.as_deref().map(own_train);
                    let names = placed
                        .into_iter()
                        .chain(scenario.spawns.iter().map(|spawn| spawn.name.clone()));
                    let mut headed = false;
                    for name in names {
                        if whole || matches(&name) {
                            if !headed {
                                lines.push(Line::Heading(scenario.name.clone()));
                                headed = true;
                            }
                            lines.push(Line::Item {
                                id,
                                name,
                                note: clock(scenario.start_time as u32),
                                dim: false,
                            });
                        }
                        id += 1;
                    }
                }
            }
            _ => {
                let mut heading = "";
                for (id, train) in catalog.trains.as_ref()?.iter().enumerate() {
                    if matches(&train.name) || matches(&train.group) {
                        if !train.group.eq_ignore_ascii_case(heading) {
                            heading = &train.group;
                            lines.push(Line::Heading(train.group.clone()));
                        }
                        lines.push(Line::Item {
                            id,
                            name: train.name.clone(),
                            note: train.engine_type.clone(),
                            dim: false,
                        });
                    }
                }
            }
        }
        Some(lines)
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

    /// Typing searches the focused column; the arrows move in it and Tab changes column.
    /// Escape empties the search; false if there was nothing to empty.
    pub fn key(&mut self, key: KeyCode, text: Option<&str>, catalog: &Catalog) -> bool {
        let lines = self.lines(self.focus, catalog).unwrap_or_default();
        let ids: Vec<usize> = lines
            .iter()
            .filter_map(|line| match line {
                Line::Item { id, .. } => Some(*id),
                Line::Heading(_) => None,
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
                self.focus = (self.focus + 1) % 3;
                None
            }
            KeyCode::ArrowLeft => {
                self.focus = (self.focus + 2) % 3;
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
        }
        true
    }

    /// Draws the three columns over `area` and the bar with the Drive button under them.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &mut self,
        canvas: &mut Canvas,
        area: Area,
        catalog: &Catalog,
        pictures: &mut Pictures,
        library: &Library,
        renderer: &Renderer,
    ) {
        let [x, y, w, h] = area;
        let bar = canvas.s(80.0);
        let gap = canvas.s(12.0);
        let height = h - bar - gap;
        let inner = w - 2.0 * gap;
        let widths = [inner * 0.27, inner * 0.33, inner * 0.40];
        let mut left = x;
        for (column, width) in widths.into_iter().enumerate() {
            let width = width.floor();
            let picture = match column {
                ROUTES => self.columns[ROUTES]
                    .picked
                    .and_then(|at| catalog.routes.as_ref()?.get(at))
                    .and_then(|route| route_picture(&route.folder)),
                TRAINS => self.columns[TRAINS]
                    .picked
                    .and_then(|at| catalog.trains.as_ref()?.get(at))
                    .and_then(|train| engine_picture(library, &train.file)),
                _ => None,
            };
            let picture = picture.and_then(|path| pictures.get(&path, canvas.overlay, renderer));
            self.column(canvas, column, [left, y, width, height], catalog, picture);
            left += width + gap;
        }
        self.bar(canvas, [x, y + h - bar, w, bar], catalog);
    }

    fn column(
        &mut self,
        canvas: &mut Canvas,
        column: usize,
        area: Area,
        catalog: &Catalog,
        picture: Option<(render::Image, [u32; 2])>,
    ) {
        let [x, mut y, w, h] = area;
        let bottom = y + h;
        canvas.card(area, PANEL);
        let pad = canvas.s(12.0);
        let lines = self.lines(column, catalog);
        let count = lines.as_deref().map_or(0, |lines| {
            lines
                .iter()
                .filter(|line| matches!(line, Line::Item { .. }))
                .count()
        });
        let title = ["Route", "Start", "Train"][column];
        canvas.bold(x + pad, y + canvas.s(12.0), 17.0, TEXT, title);
        if lines.is_some() {
            let count = count.to_string();
            let width = canvas.width(13.0, &count);
            canvas.text(x + w - pad - width, y + canvas.s(15.0), 13.0, DIM, &count);
        }
        y += canvas.s(42.0);

        let search = [x + pad, y, w - 2.0 * pad, canvas.s(30.0)];
        let focused = self.focus == column;
        if focused {
            let border = canvas.s(1.0).max(1.0);
            let ring = [
                search[0] - border,
                search[1] - border,
                search[2] + 2.0 * border,
                search[3] + 2.0 * border,
            ];
            canvas.card(ring, ACCENT);
        }
        canvas.card(search, BACK);
        canvas.hit(search, Hit::Search(column));
        let text_top = y + canvas.s(7.0);
        let typed = &self.columns[column].search;
        if typed.is_empty() {
            let hint = if focused { "Type to search" } else { "Search" };
            canvas.text(search[0] + canvas.s(9.0), text_top, 14.0, DIM, hint);
        } else {
            let room = search[2] - canvas.s(18.0);
            let shown = canvas.fit(14.0, room, typed);
            let width = canvas.text(search[0] + canvas.s(9.0), text_top, 14.0, TEXT, &shown);
            if focused {
                let caret = search[0] + canvas.s(10.0) + width;
                canvas.fill([caret, y + canvas.s(7.0), 1.0, canvas.s(16.0)], ACCENT);
            }
        }
        y += canvas.s(40.0);

        // The starts have no picture; their column is all list.
        if column != STARTS {
            let tall = (h * 0.26).min((w - 2.0 * pad) * 0.5625).floor();
            let frame = [x + pad, y, w - 2.0 * pad, tall];
            canvas.fill(frame, BACK);
            match picture {
                Some((image, [width, height])) => {
                    let fit = (frame[2] / width as f32).min(frame[3] / height as f32);
                    let (dw, dh) = (width as f32 * fit, height as f32 * fit);
                    canvas.overlay.sprite(
                        image,
                        [0.0, 0.0, width as f32, height as f32],
                        [
                            frame[0] + (frame[2] - dw) / 2.0,
                            frame[1] + (frame[3] - dh) / 2.0,
                            dw,
                            dh,
                        ],
                        [1.0; 4],
                    );
                }
                None => {
                    let width = canvas.width(13.0, "No picture");
                    let at = frame[0] + (frame[2] - width) / 2.0;
                    canvas.text(at, y + tall / 2.0 - canvas.s(7.0), 13.0, DIM, "No picture");
                }
            }
            y += tall + canvas.s(10.0);
        }

        let row = canvas.s(30.0).round();
        let visible = (((bottom - canvas.s(8.0) - y) / row).floor() as usize).max(1);
        let list = [x, y, w, visible as f32 * row];
        canvas.hit(list, Hit::List(column));
        let Some(lines) = lines else {
            canvas.text(x + pad, y + canvas.s(6.0), 14.0, DIM, "Reading...");
            return;
        };
        if lines.is_empty() {
            let why = if !self.columns[column].search.is_empty() {
                "Nothing matches"
            } else if column == STARTS {
                "No scenario here can be started"
            } else {
                "None installed"
            };
            canvas.text(x + pad, y + canvas.s(6.0), 14.0, DIM, why);
            return;
        }
        let state = &mut self.columns[column];
        state.visible = visible;
        let most = lines.len().saturating_sub(visible);
        if std::mem::take(&mut state.reveal)
            && let Some(at) = lines
                .iter()
                .position(|line| matches!(line, Line::Item { id, .. } if Some(*id) == state.picked))
            && (at < state.scroll || at >= state.scroll + visible)
        {
            state.scroll = at.saturating_sub(visible / 2);
        }
        state.scroll = state.scroll.min(most);
        let (scroll, picked) = (state.scroll, state.picked);
        let right = if most > 0 { canvas.s(8.0) } else { 0.0 };
        for (index, line) in lines.iter().skip(scroll).take(visible).enumerate() {
            let top = y + index as f32 * row;
            match line {
                Line::Heading(name) => {
                    let name = canvas.fit(13.0, w - 2.0 * pad - right, name);
                    canvas.bold(x + pad, top + canvas.s(10.0), 12.0, DIM, &name);
                    canvas.fill([x + pad, top + row - 1.0, w - 2.0 * pad, 1.0], LINE);
                }
                Line::Item {
                    id,
                    name,
                    note,
                    dim,
                } => {
                    let area = [x + canvas.s(6.0), top, w - canvas.s(12.0) - right, row];
                    let chosen = picked == Some(*id);
                    if chosen {
                        canvas.card(area, RAISED);
                        let mark = [
                            area[0],
                            top + canvas.s(5.0),
                            canvas.s(3.0),
                            row - canvas.s(10.0),
                        ];
                        canvas.fill(mark, ACCENT);
                    } else if canvas.hovered(area) {
                        canvas.card(area, HOVER);
                    }
                    canvas.hit(area, Hit::Row(column, *id));
                    let note_width = canvas.width(12.0, note);
                    let note_at = x + w - pad - right - note_width;
                    canvas.text(note_at, top + canvas.s(9.0), 12.0, DIM, note);
                    let start = x + pad + canvas.s(4.0);
                    let name = canvas.fit(14.0, note_at - start - canvas.s(10.0), name);
                    let colour = if *dim { DIM } else { TEXT };
                    canvas.text(start, top + canvas.s(7.0), 14.0, colour, &name);
                }
            }
        }
        if most > 0 {
            let track = visible as f32 * row;
            let size = (track * visible as f32 / lines.len() as f32).max(canvas.s(24.0));
            let at = y + (track - size) * scroll as f32 / most as f32;
            canvas.card([x + w - canvas.s(8.0), at, canvas.s(4.0), size], LINE);
        }
    }

    fn bar(&mut self, canvas: &mut Canvas, area: Area, catalog: &Catalog) {
        let [x, y, w, h] = area;
        canvas.card(area, PANEL);
        let pad = canvas.s(14.0);
        let button = [
            x + w - pad - canvas.s(190.0),
            y + canvas.s(16.0),
            canvas.s(190.0),
            h - canvas.s(32.0),
        ];
        let start = self.start(catalog);
        if start.is_some() {
            canvas.button(button, "Drive  (Enter)", Hit::Drive, true);
        } else {
            canvas.card(button, RAISED);
            let width = canvas.bold_width(17.0, "Drive");
            let at = button[0] + (button[2] - width) / 2.0;
            canvas.bold(at, button[1] + canvas.s(14.0), 17.0, DIM, "Drive");
        }

        let wide = canvas.s(170.0);
        let season_at = button[0] - canvas.s(24.0) - wide;
        let time_at = season_at - canvas.s(12.0) - wide;
        let own = start.as_ref().and_then(|start| {
            let scenarios = catalog.known_scenarios(&start.route)?;
            scenarios.iter().find(|s| s.folder == start.scenario)
        });
        // The label says when the value is the scenario's own and not the player's.
        let (time_label, time) = match (self.time, own) {
            (Some(minutes), _) => ("Time", clock(minutes * 60)),
            (None, Some(own)) => ("Time (scenario)", clock(own.start_time as u32)),
            (None, None) => ("Time", "Scenario".to_owned()),
        };
        let own_season = own
            .and_then(|own| SEASONS.iter().find(|(key, _)| *key == own.season))
            .map(|&(_, name)| name);
        let (season_label, season) = match (self.season, own_season) {
            (Some(season), _) => ("Season", SEASONS[season].1.to_owned()),
            (None, Some(name)) => ("Season (scenario)", name.to_owned()),
            (None, None) => ("Season", "Scenario".to_owned()),
        };
        for (at, label, value, less, more) in [
            (time_at, time_label, time, Hit::Time(-1), Hit::Time(1)),
            (
                season_at,
                season_label,
                season,
                Hit::Season(-1),
                Hit::Season(1),
            ),
        ] {
            canvas.text(at, y + canvas.s(12.0), 12.0, DIM, label);
            canvas.stepper(
                [at, y + canvas.s(32.0), wide, canvas.s(32.0)],
                &value,
                less,
                more,
            );
        }

        let room = time_at - x - pad - canvas.s(20.0);
        if !self.message.is_empty() {
            let message = canvas.fit(14.0, room, &self.message);
            canvas.text(x + pad, y + canvas.s(32.0), 14.0, BAD, &message);
        } else if let Some(start) = &start {
            let (train, from) = match &start.from {
                From::Spawn { spawn, train } => {
                    let name = catalog
                        .trains
                        .iter()
                        .flatten()
                        .find(|choice| choice.file == *train)
                        .map_or_else(String::new, |choice| choice.name.clone());
                    (name, spawn.name.as_str())
                }
                From::Placed { service } => (own_train(service), "Where the scenario has it"),
            };
            let route = catalog
                .routes
                .iter()
                .flatten()
                .find(|route| route.folder == start.route)
                .map_or("", |route| &route.name);
            let train = canvas.fit(16.0, room, &train);
            canvas.bold(x + pad, y + canvas.s(19.0), 16.0, TEXT, &train);
            let place = format!("{from}  ·  {route}");
            let place = canvas.fit(13.0, room, &place);
            canvas.text(x + pad, y + canvas.s(44.0), 13.0, DIM, &place);
        } else {
            canvas.text(
                x + pad,
                y + canvas.s(32.0),
                14.0,
                DIM,
                "Pick a route, a start and a train",
            );
        }
    }
}

/// What the list calls the train a scenario has placed.
fn own_train(service: &str) -> String {
    if service.is_empty() {
        "Scenario's train".to_owned()
    } else {
        format!("Scenario's train: {service}")
    }
}

/// Seconds since midnight as `HH:MM`.
pub fn clock(seconds: u32) -> String {
    format!("{:02}:{:02}", seconds / 3600 % 24, seconds / 60 % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn time_steps_through_the_scenarios_own() {
        let mut setup = Setup::new();
        setup.change_time(1);
        assert_eq!(setup.time, Some(0));
        setup.change_time(-1);
        assert_eq!(setup.time, None);
        setup.change_time(-1);
        assert_eq!(setup.time, Some(23 * 60 + 30));
    }

    #[test]
    fn season_steps_through_the_scenarios_own() {
        let mut setup = Setup::new();
        setup.change_season(-1);
        assert_eq!(setup.season, Some(3));
        setup.change_season(1);
        assert_eq!(setup.season, None);
    }

    #[test]
    fn writes_a_clock() {
        assert_eq!(clock(0), "00:00");
        assert_eq!(clock(86_400 + 3_660), "01:01");
    }
}

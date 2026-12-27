//! Drawing the setup screen: the tabs, the columns, the scenario's details and the bar with
//! Drive in it.

use std::path::PathBuf;

use assets::Library;
use render::Renderer;

use super::super::catalog::{
    Catalog, ScenarioItem, blueprint_picture, engine_picture, route_picture,
};
use super::super::draw::*;
use super::super::pictures::Pictures;
use super::lines::Line;
use super::{
    FILTERS, From, ROUTES, SEASONS, STARTS, Setup, TRAINS, Tab, clock, duration, own_train,
};

type Picture = Option<(render::Image, [u32; 2])>;

impl Setup {
    /// Draws the tabs, the columns under them and the bar with the Drive button at the bottom.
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
        let tabs = canvas.s(40.0);
        self.tab_bar(canvas, [x, y, w, tabs]);
        let (y, h) = (y + tabs + canvas.s(10.0), h - tabs - canvas.s(10.0));
        let bar = canvas.s(80.0);
        let gap = canvas.s(12.0);
        let height = h - bar - gap;
        let inner = w - 2.0 * gap;
        let widths = [inner * 0.26, inner * 0.36, inner * 0.38].map(f32::floor);
        let chooses_train = self.chooses_train(catalog);
        if !chooses_train && self.focus == TRAINS {
            self.focus = STARTS;
        }
        let mut left = x;
        for (column, width) in widths.into_iter().enumerate() {
            let area = [left, y, width, height];
            left += width + gap;
            let path = match column {
                ROUTES => self.columns[ROUTES]
                    .picked
                    .and_then(|at| catalog.routes.as_ref()?.get(at))
                    .and_then(|route| route_picture(&route.folder)),
                TRAINS if chooses_train => self.train_face(catalog, library),
                TRAINS => self.scenario_face(catalog, library),
                _ => None,
            };
            let picture = path.and_then(|path| pictures.get(&path, canvas.overlay, renderer));
            if column == TRAINS && !chooses_train {
                let missing = self.engine_missing(catalog, library);
                self.details(canvas, area, catalog, picture, missing);
            } else {
                self.column(canvas, column, area, catalog, picture);
            }
        }
        self.bar(canvas, [x, y + h - bar, w, bar], catalog);
    }

    fn train_face(&mut self, catalog: &Catalog, library: &Library) -> Option<PathBuf> {
        let train = catalog.trains.as_ref()?.get(self.columns[TRAINS].picked?)?;
        self.faces
            .entry(train.file.clone())
            .or_insert_with(|| engine_picture(library, &train.file))
            .clone()
    }

    fn scenario_face(&mut self, catalog: &Catalog, library: &Library) -> Option<PathBuf> {
        let (_, scenario, _) = self.picked_start(catalog)?;
        let id = scenario.engine.as_ref()?;
        let key = PathBuf::from(format!("{}/{}/{}", id.provider, id.product, id.path));
        self.faces
            .entry(key)
            .or_insert_with(|| blueprint_picture(library, id))
            .clone()
    }

    /// Whether the picked scenario names an engine whose pack is not installed.
    fn engine_missing(&mut self, catalog: &Catalog, library: &Library) -> bool {
        let Some((_, scenario, _)) = self.picked_start(catalog) else {
            return false;
        };
        let Some(id) = scenario.engine.as_ref() else {
            return false;
        };
        let key = PathBuf::from(format!("{}/{}/{}", id.provider, id.product, id.path));
        !*self.installed.entry(key).or_insert_with(|| {
            library
                .find_blueprint(&id.provider, &id.product, &id.path)
                .is_some()
        })
    }

    fn tab_bar(&mut self, canvas: &mut Canvas, area: Area) {
        let [mut x, y, _, h] = area;
        for tab in Tab::ALL {
            let wide = canvas.bold_width(15.0, tab.label()) + canvas.s(36.0);
            let here = [x, y, wide, h];
            let chosen = self.tab == tab;
            if chosen {
                canvas.card(here, RAISED);
                canvas.fill([x, y + h - canvas.s(3.0), wide, canvas.s(3.0)], ACCENT);
            } else if canvas.hovered(here) {
                canvas.card(here, HOVER);
            }
            canvas.hit(here, Hit::Tab(tab));
            let colour = if chosen { TEXT } else { DIM };
            let top = y + (h - canvas.s(17.0)) / 2.0;
            canvas.bold(x + canvas.s(18.0), top, 15.0, colour, tab.label());
            x += wide + canvas.s(4.0);
        }
        canvas.fill([area[0], y + h, area[2], 1.0], LINE);
    }

    fn column(
        &mut self,
        canvas: &mut Canvas,
        column: usize,
        area: Area,
        catalog: &Catalog,
        picture: Picture,
    ) {
        let [x, mut y, w, h] = area;
        let bottom = y + h;
        canvas.card(area, PANEL);
        let pad = canvas.s(12.0);
        let lines = self.lines(column, catalog);
        // Trains are counted in their groups, so the open group's are not counted twice.
        let count: usize = lines
            .iter()
            .flatten()
            .map(|line| match line {
                Line::Item { indent: true, .. } if column == TRAINS => 0,
                Line::Item { .. } => 1,
                Line::Group { count, .. } => *count,
                Line::Heading(_) => 0,
            })
            .sum();
        let title = match (column, self.tab) {
            (ROUTES, _) => "Route",
            (STARTS, Tab::QuickDrive) => "Start",
            (STARTS, _) => "Scenario",
            _ => "Train",
        };
        canvas.bold(x + pad, y + canvas.s(12.0), 17.0, TEXT, title);
        if lines.is_some() {
            let count = count.to_string();
            let width = canvas.width(13.0, &count);
            canvas.text(x + w - pad - width, y + canvas.s(15.0), 13.0, DIM, &count);
        }
        y += canvas.s(42.0);
        self.search_box(canvas, column, [x + pad, y, w - 2.0 * pad, canvas.s(30.0)]);
        y += canvas.s(40.0);

        // The original filters its loco list by type and sorts it by name, and sorts its
        // scenario list by the column headers.
        let half = (w - 2.0 * pad - canvas.s(8.0)) / 2.0;
        let left = [x + pad, y, half, canvas.s(30.0)];
        let right = [x + pad + half + canvas.s(8.0), y, half, canvas.s(30.0)];
        if column == TRAINS {
            let value = |filter: usize| {
                let (all, values) = FILTERS[filter];
                self.filters[filter].map_or(all, |at| values[at].0)
            };
            let step = |filter, by| Hit::TrainFilter(filter, by);
            canvas.stepper(left, value(0), step(0, -1), step(0, 1));
            let label = if self.trains_descending { "Z-A" } else { "A-Z" };
            canvas.button(right, label, Hit::TrainSort, false);
            y += canvas.s(36.0);
            // The continent names are long, so each of these has a row to itself.
            for filter in [1, 2] {
                let row = [x + pad, y, w - 2.0 * pad, canvas.s(30.0)];
                canvas.stepper(row, value(filter), step(filter, -1), step(filter, 1));
                y += canvas.s(36.0);
            }
            y += canvas.s(4.0);
        } else if column == STARTS && self.tab != Tab::QuickDrive {
            let value = format!("By {}", self.sort.label().to_lowercase());
            canvas.stepper(left, &value, Hit::ScenarioSort(-1), Hit::ScenarioSort(1));
            let label = if self.scenarios_descending {
                "Descending"
            } else {
                "Ascending"
            };
            canvas.button(right, label, Hit::ScenarioOrder, false);
            y += canvas.s(40.0);
        }

        if column != STARTS {
            y = frame_picture(canvas, [x + pad, y, w - 2.0 * pad, h], picture);
        }
        self.list(canvas, column, [x, y, w, bottom - canvas.s(8.0) - y], lines);
    }

    fn search_box(&self, canvas: &mut Canvas, column: usize, search: Area) {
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
        let text_top = search[1] + canvas.s(7.0);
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
                canvas.fill([caret, text_top, 1.0, canvas.s(16.0)], ACCENT);
            }
        }
    }

    /// The scrolling list of a column. Rows differ in height, so the scroll is in lines.
    fn list(&mut self, canvas: &mut Canvas, column: usize, area: Area, lines: Option<Vec<Line>>) {
        let [x, y, w, room] = area;
        let pad = canvas.s(12.0);
        canvas.hit(area, Hit::List(column));
        let Some(lines) = lines else {
            canvas.text(x + pad, y + canvas.s(6.0), 14.0, DIM, "Reading...");
            return;
        };
        if lines.is_empty() {
            let why = if !self.columns[column].search.is_empty() {
                "Nothing matches"
            } else if column == STARTS {
                match self.tab {
                    Tab::QuickDrive => "No Quick Drive starts on this route",
                    _ => "No scenarios of this kind on this route",
                }
            } else {
                "None installed"
            };
            canvas.text(x + pad, y + canvas.s(6.0), 14.0, DIM, why);
            return;
        }
        let heights: Vec<f32> = lines
            .iter()
            .map(|line| match line {
                Line::Item { detail, .. } if !detail.is_empty() => canvas.s(50.0).round(),
                Line::Group { .. } => canvas.s(34.0).round(),
                _ => canvas.s(30.0).round(),
            })
            .collect();
        // The first line from which everything to the end fits: the furthest the list scrolls.
        let mut most = lines.len();
        let mut filled = 0.0;
        while most > 0 && filled + heights[most - 1] <= room {
            most -= 1;
            filled += heights[most];
        }
        let state = &mut self.columns[column];
        let fits_from = |from: usize| {
            let mut used = 0.0;
            heights[from..]
                .iter()
                .take_while(|&&h| {
                    used += h;
                    used <= room
                })
                .count()
                .max(1)
        };
        if std::mem::take(&mut state.reveal)
            && let Some(at) = lines.iter().position(
                |line| matches!(line, Line::Item { id, indent, .. } if Some(*id) == state.picked && (column != TRAINS || *indent)),
            )
            && (at < state.scroll || at >= state.scroll + fits_from(state.scroll))
        {
            state.scroll = at.saturating_sub(fits_from(at.saturating_sub(2)) / 2);
        }
        state.scroll = state.scroll.min(most);
        state.visible = fits_from(state.scroll);
        let (scroll, picked, visible) = (state.scroll, state.picked, state.visible);
        let right = if most > 0 { canvas.s(8.0) } else { 0.0 };
        let mut top = y;
        for (line, &row) in lines.iter().zip(&heights).skip(scroll).take(visible) {
            match line {
                Line::Heading(name) => {
                    let name = canvas.fit(12.0, w - 2.0 * pad - right, name);
                    canvas.bold(x + pad, top + canvas.s(10.0), 12.0, DIM, &name);
                    canvas.fill([x + pad, top + row - 1.0, w - 2.0 * pad, 1.0], LINE);
                }
                Line::Group {
                    id,
                    name,
                    count,
                    open,
                } => {
                    let area = [
                        x + canvas.s(6.0),
                        top + 1.0,
                        w - canvas.s(12.0) - right,
                        row - 2.0,
                    ];
                    if canvas.hovered(area) {
                        canvas.card(area, HOVER);
                    }
                    canvas.hit(area, Hit::Group(*id));
                    let arrow = if *open { "v" } else { ">" };
                    canvas.text(
                        x + pad + canvas.s(2.0),
                        top + canvas.s(8.0),
                        14.0,
                        DIM,
                        arrow,
                    );
                    let count = count.to_string();
                    let count_width = canvas.width(12.0, &count);
                    let count_at = x + w - pad - right - count_width;
                    canvas.text(count_at, top + canvas.s(10.0), 12.0, DIM, &count);
                    let start = x + pad + canvas.s(20.0);
                    let name = canvas.fit(15.0, count_at - start - canvas.s(10.0), name);
                    canvas.bold(start, top + canvas.s(8.0), 15.0, TEXT, &name);
                }
                Line::Item {
                    id,
                    name,
                    note,
                    detail,
                    dim,
                    indent,
                } => {
                    let inset = if *indent && column == TRAINS {
                        canvas.s(18.0)
                    } else {
                        0.0
                    };
                    let area = [
                        x + canvas.s(6.0) + inset,
                        top,
                        w - canvas.s(12.0) - right - inset,
                        row,
                    ];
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
                    let start = x + pad + canvas.s(4.0) + inset;
                    let name = canvas.fit(14.0, note_at - start - canvas.s(10.0), name);
                    let colour = if *dim { DIM } else { TEXT };
                    canvas.text(start, top + canvas.s(7.0), 14.0, colour, &name);
                    if !detail.is_empty() {
                        let detail = canvas.fit(12.0, x + w - pad - right - start, detail);
                        canvas.text(start, top + canvas.s(28.0), 12.0, DIM, &detail);
                    }
                }
            }
            top += row;
        }
        if most > 0 {
            let size = (room * visible as f32 / lines.len() as f32).max(canvas.s(24.0));
            let at = y + (room - size) * scroll as f32 / most as f32;
            canvas.card([x + w - canvas.s(8.0), at, canvas.s(4.0), size], LINE);
        }
    }

    /// What the picked scenario gives the player: its train, when and how long, and what it
    /// is about.
    fn details(
        &mut self,
        canvas: &mut Canvas,
        area: Area,
        catalog: &Catalog,
        picture: Picture,
        missing: bool,
    ) {
        let [x, mut y, w, h] = area;
        let bottom = y + h;
        canvas.card(area, PANEL);
        let pad = canvas.s(12.0);
        canvas.bold(x + pad, y + canvas.s(12.0), 17.0, TEXT, "Your train");
        y += canvas.s(42.0);
        let Some((_, scenario, _)) = self.picked_start(catalog) else {
            canvas.text(x + pad, y, 14.0, DIM, "Pick a scenario");
            return;
        };
        let room = w - 2.0 * pad;
        y = frame_picture(canvas, [x + pad, y, room, h], picture);
        let engine = own_train(scenario);
        let engine = engine.strip_prefix("Scenario's train: ").unwrap_or(&engine);
        let engine = canvas.fit(17.0, room, engine);
        canvas.bold(x + pad, y, 17.0, TEXT, &engine);
        y += canvas.s(26.0);
        if missing {
            let why = canvas.fit(13.0, room, "Not installed: this train's pack is missing");
            canvas.text(x + pad, y, 13.0, BAD, &why);
            y += canvas.s(22.0);
        }
        if let Some(service) = scenario.player.as_deref().filter(|s| !s.is_empty()) {
            let service = canvas.fit(13.0, room, service);
            canvas.text(x + pad, y, 13.0, DIM, &service);
            y += canvas.s(22.0);
        }
        y += canvas.s(8.0);
        let season = SEASONS
            .iter()
            .find(|(key, _)| *key == scenario.season)
            .map_or("", |&(_, name)| name);
        let facts = [
            ("Starts", clock(scenario.start_time as u32)),
            ("Takes", duration(scenario.minutes)),
            ("Season", season.to_owned()),
        ];
        let column = room / 3.0;
        for (index, (label, value)) in facts.iter().enumerate() {
            let at = x + pad + index as f32 * column;
            canvas.text(at, y, 12.0, DIM, label);
            let value = if value.is_empty() { "-" } else { value };
            canvas.bold(at, y + canvas.s(17.0), 15.0, TEXT, value);
        }
        y += canvas.s(50.0);
        canvas.fill([x + pad, y, room, 1.0], LINE);
        y += canvas.s(12.0);
        let line = canvas.s(20.0);
        for text in canvas.wrap(13.0, room, &description(scenario)) {
            if y + line > bottom - pad {
                break;
            }
            canvas.text(x + pad, y, 13.0, DIM, &text);
            y += line;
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

        let mut left = button[0];
        if self.saved(catalog).is_some() {
            let saved = canvas.s(150.0);
            left -= canvas.s(10.0) + saved;
            canvas.button(
                [left, button[1], saved, button[3]],
                "Resume saved",
                Hit::Saved,
                false,
            );
        }

        let wide = canvas.s(170.0);
        let season_at = left - canvas.s(24.0) - wide;
        let time_at = season_at - canvas.s(12.0) - wide;
        let own = self.picked_start(catalog).map(|(_, scenario, _)| scenario);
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
            return;
        }
        let (Some(start), Some(own)) = (&start, own) else {
            let hint = match self.tab {
                Tab::QuickDrive => "Pick a route, a start and a train",
                _ => "Pick a route and a scenario",
            };
            canvas.text(x + pad, y + canvas.s(32.0), 14.0, DIM, hint);
            return;
        };
        let route = catalog
            .routes
            .iter()
            .flatten()
            .find(|route| route.folder == start.route)
            .map_or("", |route| &route.name);
        let (title, place) = match &start.from {
            From::Spawn { spawn, train } => {
                let name = catalog
                    .trains
                    .iter()
                    .flatten()
                    .find(|choice| choice.file == *train)
                    .map_or_else(String::new, |choice| choice.name.clone());
                (name, format!("{}  ·  {route}", spawn.name))
            }
            From::Placed | From::Saved => {
                let engine = own_train(own);
                let engine = engine.strip_prefix("Scenario's train: ").unwrap_or(&engine);
                (own.name.clone(), format!("{engine}  ·  {route}"))
            }
        };
        let title = canvas.fit(16.0, room, &title);
        canvas.bold(x + pad, y + canvas.s(19.0), 16.0, TEXT, &title);
        let place = canvas.fit(13.0, room, &place);
        canvas.text(x + pad, y + canvas.s(44.0), 13.0, DIM, &place);
    }
}

/// Draws `picture` fitted into a 16:9 frame at the top of `area`; returns the top of the room
/// under it.
fn frame_picture(canvas: &mut Canvas, area: Area, picture: Picture) -> f32 {
    let [x, y, w, h] = area;
    let tall = (h * 0.26).min(w * 0.5625).floor();
    let frame = [x, y, w, tall];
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
    y + tall + canvas.s(12.0)
}

/// The scenario's description as plain text: authors put HTML-like tags in some.
fn description(scenario: &ScenarioItem) -> String {
    let mut text = String::with_capacity(scenario.description.len());
    let mut in_tag = false;
    for c in scenario.description.chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            _ if !in_tag => text.push(c),
            _ => {}
        }
    }
    if text.trim().is_empty() {
        "No description.".to_owned()
    } else {
        text
    }
}

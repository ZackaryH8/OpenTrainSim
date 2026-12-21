//! The menu drawn over the route before a drive: scenario, then where to start, then the loco group, then the train in it.

use std::path::PathBuf;

use render::Overlay;
use winit::keyboard::KeyCode;
use world::SpawnPoint;

use crate::fleet::Choice;
use crate::route::ScenarioInfo;

/// Pixels of text.
const TITLE: f32 = 30.0;
const SIZE: f32 = 22.0;
const SMALL: f32 = 16.0;
const ROW: f32 = 30.0;
const ROWS: usize = 16;
const TEXT: [f32; 4] = [0.92, 0.92, 0.92, 1.0];
const DIM: [f32; 4] = [0.6, 0.65, 0.7, 1.0];
const CHOSEN: [f32; 4] = [1.0, 0.85, 0.3, 1.0];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Step {
    Scenario,
    Spawn,
    /// TSC lists trains under their loco group (the consist's `LocoName`) first.
    Group,
    Train,
}

/// What the player decided.
pub enum Outcome {
    /// Nothing yet.
    Open,
    /// Leave the menu and go on driving, or quit if there is no train yet.
    Close,
    Start {
        spawn: SpawnPoint,
        train: PathBuf,
        /// Seconds since midnight.
        start_time: f32,
    },
}

pub struct Menu {
    scenarios: Vec<ScenarioInfo>,
    trains: Vec<Choice>,
    step: Step,
    /// The highlighted row of each step.
    cursor: [usize; 4],
    /// Each loco group: its name and the range of `trains` in it. `trains` is sorted by group.
    groups: Vec<(String, std::ops::Range<usize>)>,
    /// Why the last start failed.
    pub message: String,
}

impl Menu {
    pub fn new(scenarios: Vec<ScenarioInfo>, trains: Vec<Choice>) -> Self {
        let mut groups: Vec<(String, std::ops::Range<usize>)> = Vec::new();
        for (index, train) in trains.iter().enumerate() {
            match groups.last_mut() {
                Some((name, range)) if name.eq_ignore_ascii_case(&train.group) => {
                    range.end = index + 1
                }
                _ => groups.push((train.group.clone(), index..index + 1)),
            }
        }
        Self {
            scenarios,
            trains,
            groups,
            step: Step::Scenario,
            cursor: [0; 4],
            message: String::new(),
        }
    }

    fn rows(&self) -> usize {
        match self.step {
            Step::Scenario => self.scenarios.len(),
            Step::Spawn => self.scenario().map_or(0, |s| s.spawns.len()),
            Step::Group => self.groups.len(),
            Step::Train => self.group().map_or(0, |(_, range)| range.len()),
        }
    }

    fn group(&self) -> Option<&(String, std::ops::Range<usize>)> {
        self.groups.get(self.cursor[Step::Group as usize])
    }

    fn scenario(&self) -> Option<&ScenarioInfo> {
        self.scenarios.get(self.cursor[0])
    }

    fn spawn(&self) -> Option<&SpawnPoint> {
        self.scenario()?.spawns.get(self.cursor[1])
    }

    pub fn key(&mut self, key: KeyCode) -> Outcome {
        let rows = self.rows();
        let cursor = &mut self.cursor[self.step as usize];
        match key {
            KeyCode::ArrowDown => *cursor = (*cursor + 1).min(rows.saturating_sub(1)),
            KeyCode::ArrowUp => *cursor = cursor.saturating_sub(1),
            KeyCode::PageDown => *cursor = (*cursor + ROWS).min(rows.saturating_sub(1)),
            KeyCode::PageUp => *cursor = cursor.saturating_sub(ROWS),
            KeyCode::Home => *cursor = 0,
            KeyCode::End => *cursor = rows.saturating_sub(1),
            KeyCode::Escape | KeyCode::Backspace => match self.step {
                Step::Scenario => return Outcome::Close,
                Step::Spawn => self.step = Step::Scenario,
                Step::Group => {
                    self.step = if self.scenario().is_some_and(|s| s.spawns.len() == 1) {
                        Step::Scenario
                    } else {
                        Step::Spawn
                    }
                }
                Step::Train => self.step = Step::Group,
            },
            KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space if rows > 0 => {
                self.message.clear();
                match self.step {
                    Step::Scenario => {
                        self.cursor[1] = 0;
                        // A scenario with one start needs no question.
                        self.step = if self.scenario().is_some_and(|s| s.spawns.len() == 1) {
                            Step::Group
                        } else {
                            Step::Spawn
                        };
                    }
                    Step::Spawn => self.step = Step::Group,
                    Step::Group => {
                        self.cursor[Step::Train as usize] = 0;
                        self.step = Step::Train;
                    }
                    Step::Train => {
                        let index = self
                            .group()
                            .map(|(_, range)| range.start + self.cursor[Step::Train as usize]);
                        if let (Some(scenario), Some(spawn), Some(train)) = (
                            self.scenario(),
                            self.spawn(),
                            index.and_then(|i| self.trains.get(i)),
                        ) {
                            return Outcome::Start {
                                spawn: spawn.clone(),
                                train: train.file.clone(),
                                start_time: scenario.start_time,
                            };
                        }
                    }
                }
            }
            _ => {}
        }
        Outcome::Open
    }

    pub fn draw(&self, overlay: &mut Overlay, size: (u32, u32)) {
        let (width, height) = (size.0 as f32, size.1 as f32);
        let panel_width = (width - 40.0).clamp(300.0, 900.0);
        let panel_height = ROW * (ROWS as f32 + 4.5);
        let (left, top) = (
            (width - panel_width) / 2.0,
            ((height - panel_height) / 2.0).max(10.0),
        );
        overlay.rect(
            left,
            top,
            panel_width,
            panel_height,
            [0.04, 0.06, 0.09, 0.88],
        );
        let x = left + 16.0;
        let mut y = top + 10.0;
        let title = match self.step {
            Step::Scenario => "Choose a scenario".to_owned(),
            Step::Spawn => format!(
                "{}: choose where to start",
                self.scenario().map_or("", |s| &s.name)
            ),
            Step::Group => format!(
                "Starting at {}: choose a locomotive",
                self.spawn().map_or("", |s| &s.name)
            ),
            Step::Train => format!(
                "{}: choose a train",
                self.group().map_or("", |(name, _)| name)
            ),
        };
        overlay.text(x, y, TITLE, CHOSEN, &title);
        y += ROW * 1.7;

        let labels: Vec<(String, String)> = match self.step {
            Step::Scenario => self
                .scenarios
                .iter()
                .map(|s| (s.name.clone(), format!("{} starts", s.spawns.len())))
                .collect(),
            Step::Spawn => self
                .scenario()
                .into_iter()
                .flat_map(|s| &s.spawns)
                .map(|p| {
                    let way = if p.direction == world::Direction::Backwards {
                        "backwards"
                    } else {
                        "forwards"
                    };
                    (p.name.clone(), format!("{:.0} m {way}", p.at))
                })
                .collect(),
            Step::Group => self
                .groups
                .iter()
                .map(|(name, range)| (name.clone(), format!("{} trains", range.len())))
                .collect(),
            Step::Train => self
                .group()
                .into_iter()
                .flat_map(|(_, range)| &self.trains[range.clone()])
                .map(|t| (t.name.clone(), t.engine_type.clone()))
                .collect(),
        };
        let cursor = self.cursor[self.step as usize];
        let first = cursor
            .saturating_sub(ROWS / 2)
            .min(labels.len().saturating_sub(ROWS));
        for (index, (name, note)) in labels.iter().enumerate().skip(first).take(ROWS) {
            let chosen = index == cursor;
            if chosen {
                overlay.rect(
                    left + 8.0,
                    y - 3.0,
                    panel_width - 16.0,
                    ROW,
                    [0.2, 0.3, 0.45, 0.9],
                );
            }
            let note_width = overlay.text_width(SIZE, note);
            let note_x = left + panel_width - 16.0 - note_width;
            // Long names stop short of the note beside them.
            let mut name = name.clone();
            while overlay.text_width(SIZE, &name) > note_x - x - 16.0 && name.pop().is_some() {}
            overlay.text(x, y, SIZE, if chosen { CHOSEN } else { TEXT }, &name);
            overlay.text(note_x, y, SIZE, DIM, note);
            y += ROW;
        }
        if labels.is_empty() {
            overlay.text(x, y, SIZE, DIM, "nothing to choose from");
        }
        let bottom = top + panel_height - ROW - 4.0;
        if !self.message.is_empty() {
            overlay.text(
                x,
                bottom - ROW,
                SMALL + 2.0,
                [1.0, 0.45, 0.4, 1.0],
                &self.message,
            );
        }
        overlay.text(
            x,
            bottom,
            SMALL,
            DIM,
            "Up/Down choose   Enter go on   Backspace back   Esc close",
        );
    }
}

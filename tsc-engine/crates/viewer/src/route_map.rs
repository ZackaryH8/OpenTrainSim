//! The route map on the whole screen (spec: `route-map.md`): what it is doing, and what the mouse
//! and its buttons do to it. The drive goes on under it.
//!
//! `view` is the part of the route shown, `chart` what there is to show, `scene` draws it, `tasks`
//! words the task list, and `layout` and `screen` place and draw what is round the map.

mod art;
mod chart;
mod layout;
mod scene;
mod screen;
pub(crate) mod tasks;
#[cfg(test)]
mod tests;
mod view;

use std::path::Path;

use assets::Library;
use render::{Overlay, Renderer};
use world::{End, Guid, MapBlueprint, TrackFollower, TrackGraph};

use crate::signals::{OnMap, Signals};
use crate::timetable::Timetable;
use art::Art;
pub use chart::{Chart, Shapes};
use layout::{Button, Layout, Part, Scroll};
use tasks::{Row, State, Words};
use view::MapView;

/// Kilometres across the screen when a task and when the train is gone to.
const TASK_WIDTH: f64 = 1.0;
const TRAIN_WIDTH: f64 = 0.5;
/// The same before the map has been anywhere: over the origin of the route.
const FIRST_WIDTH: f64 = 10.0;
/// Seconds between two steps of an arrow held down.
const REPEAT: f64 = 0.333;
/// How much wider and narrower a notch of the wheel makes the map.
const WHEEL: [f64; 2] = [1.25, 0.8];
/// Seconds in which half of the speed of a map held still is gone.
const HELD_HALF_LIFE: f64 = 0.7;
/// Pixels a second the map loses, each second, once let go. The game moves it by its speed each
/// frame, whatever its length; here a frame is a 60th of a second, worked out in such steps
/// whatever the frame rate, so that the map goes the same way at any of them.
const LET_GO_LOSS: f64 = 100.0;
const TICK: f64 = 1.0 / 60.0;

/// A vehicle of a train.
#[derive(Debug, Clone, Copy)]
pub struct Vehicle {
    pub at: [f64; 2],
    /// East and north: the way its front points.
    pub heading: [f32; 2],
    pub length: f32,
    pub engine: bool,
}

/// What the map shows of the drive as it is now.
pub struct Live<'a> {
    pub chart: &'a Chart,
    pub graph: &'a TrackGraph,
    pub signals: Option<&'a Signals>,
    pub vehicles: Vec<Vehicle>,
    /// The vehicles of the other trains.
    pub others: Vec<Vehicle>,
    /// Which of the vehicles the player drives.
    pub driver: usize,
    pub front: TrackFollower,
    /// What the player's service is called.
    pub service: String,
    /// In a free roam scenario all points can be switched here, else only those worked by hand.
    pub free_roam: bool,
    /// In a career scenario no signals are shown.
    pub career: bool,
    pub timetable: Option<&'a Timetable>,
    /// Where the driven train's way turns round, ahead of it.
    pub turns: Vec<[f64; 2]>,
}

impl Live<'_> {
    fn train(&self) -> Option<[f64; 2]> {
        Some(self.vehicles.get(self.driver)?.at)
    }

    /// What the signal that is this object shows here, if it is shown at all.
    fn signal(&self, object: Guid) -> Option<OnMap> {
        self.signals.filter(|_| !self.career)?.on_map(object)
    }

    /// The ribbons the points lead over from the front of the train, each way until `reach`
    /// metres are passed.
    fn way(&self, reach: f32) -> Vec<Guid> {
        let mut way = vec![self.front.ribbon];
        let ahead = if self.front.forward {
            End::Finish
        } else {
            End::Start
        };
        for first in [ahead, other(ahead)] {
            let (mut ribbon, mut end) = (self.front.ribbon, first);
            let mut gone = 0.0;
            while gone < reach {
                let Some((next, entered)) = self.graph.next(ribbon, end) else {
                    break;
                };
                way.push(next);
                (ribbon, end) = (next, other(entered));
                gone += self.graph.length(next).unwrap_or(0.0).max(0.01);
            }
        }
        way
    }
}

fn other(end: End) -> End {
    match end {
        End::Start => End::Finish,
        End::Finish => End::Start,
    }
}

/// What the map asks of the game.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Reply {
    Close,
    /// Move these points on.
    Switch(usize),
}

/// The pointer's shape over the map.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pointer {
    Arrow,
    /// Over points that can be switched.
    Lever,
    /// Control is held: a click goes there.
    Cross,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Click {
    Left,
    Right,
}

/// The map being pulled about.
#[derive(Debug, Default)]
struct Drag {
    left: bool,
    right: bool,
    /// Far enough to be more than a click.
    moved: bool,
    last: [f64; 2],
    /// Pixels a frame.
    speed: [f64; 2],
    /// Seconds passed since the last frame's step of the momentum, not yet worked out.
    owed: f64,
}

pub struct RouteMap {
    look: MapBlueprint,
    words: Words,
    art: Art,
    view: MapView,
    open: bool,
    /// Shown before, so that it opens where it was left.
    seen: bool,
    rows: Vec<Row>,
    selected: Option<usize>,
    /// The task list was the last thing clicked.
    list_focused: bool,
    scroll: Scroll,
    /// The map stays on the train.
    follow: bool,
    drag: Drag,
    pointer: [f64; 2],
    /// What the left button went down on, beside the map.
    held: Option<Part>,
    /// Seconds until the arrow held takes its next step.
    repeat: f64,
    /// The task gone to, written at its place.
    label: Option<(String, [f64; 2])>,
    /// Seconds since it opened, for what moves by itself.
    clock: f64,
}

impl RouteMap {
    /// `look` is the route's map blueprint, `game` the game's folder.
    pub fn new(
        look: MapBlueprint,
        library: &Library,
        game: &Path,
        overlay: &mut Overlay,
        renderer: &Renderer,
    ) -> Self {
        Self {
            words: Words::open(game),
            art: Art::load(&look, library, game, overlay, renderer),
            look,
            view: MapView::new(),
            open: false,
            seen: false,
            rows: Vec::new(),
            selected: None,
            list_focused: false,
            scroll: Scroll::default(),
            follow: false,
            drag: Drag::default(),
            pointer: [-1.0; 2],
            held: None,
            repeat: 0.0,
            label: None,
            clock: 0.0,
        }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn open(&mut self, live: &Live, size: (u32, u32)) {
        self.open = true;
        self.clock = 0.0;
        self.view.set_size(size);
        self.rows = live.timetable.map_or_else(Vec::new, |timetable| {
            let places = &live.chart.places;
            tasks::rows(
                timetable.progress(),
                places,
                &live.service,
                &self.words,
                false,
            )
        });
        let pending = |row: &Row| row.state == State::Pending;
        self.selected = self.rows.iter().position(pending);
        self.scroll = Scroll::default();
        self.show_label();
        if !std::mem::replace(&mut self.seen, true) {
            // Without a task the map is where it starts, as in the game.
            let (at, width) = self
                .task()
                .map_or(([0.0; 2], FIRST_WIDTH), |task| (task, TASK_WIDTH));
            self.view.jump(at, width);
        }
    }

    pub fn close(&mut self) {
        self.open = false;
        self.drag = Drag::default();
        self.held = None;
        // It opens again where it is now.
        self.view.stop();
    }

    /// Where the selected task is.
    fn task(&self) -> Option<[f64; 2]> {
        self.rows.get(self.selected?)?.at
    }

    fn show_label(&mut self) {
        let row = self.selected.and_then(|row| self.rows.get(row));
        self.label = row.and_then(|row| Some((row.sentence.clone(), row.at?)));
    }

    fn go_to_task(&mut self) {
        self.follow = false;
        self.drag.speed = [0.0; 2];
        if let Some(task) = self.task() {
            self.view.fly(task, TASK_WIDTH);
        }
    }

    /// Selects a row of the list, and goes there unless the train is followed.
    fn select(&mut self, row: usize) {
        self.selected = Some(row);
        self.list_focused = true;
        if !self.follow {
            self.go_to_task();
        }
        self.show_label();
    }

    fn follow_train(&mut self, live: &Live) {
        self.drag.speed = [0.0; 2];
        self.follow = !self.follow;
        if self.follow
            && let Some(train) = live.train()
        {
            self.view.fly(train, TRAIN_WIDTH);
        }
    }

    /// `seconds` have passed with the map on a screen of `size`.
    pub fn update(&mut self, seconds: f64, live: &Live, size: (u32, u32)) {
        self.clock += seconds;
        self.view.set_size(size);
        if let Some(timetable) = live.timetable {
            tasks::refresh(&mut self.rows, timetable.progress());
        }
        let speed = self.drag.speed[0].hypot(self.drag.speed[1]);
        if speed > 0.0 && self.drag.moved {
            let slower = speed * 0.5_f64.powf(seconds / HELD_HALF_LIFE);
            let slower = if slower < 0.5 { 0.0 } else { slower };
            self.drag.speed = self.drag.speed.map(|part| part * slower / speed);
        } else if speed > 0.0 {
            // Whole frames of a 60th of a second, so that the map goes the same way at any frame rate.
            self.drag.owed += seconds;
            while self.drag.owed >= TICK - 1e-9 && self.drag.speed != [0.0; 2] {
                self.drag.owed -= TICK;
                let speed = self.drag.speed[0].hypot(self.drag.speed[1]);
                self.view.pan(self.drag.speed);
                let slower = (speed - LET_GO_LOSS * TICK).max(0.0);
                self.drag.speed = self.drag.speed.map(|part| part * slower / speed);
            }
            if self.drag.speed == [0.0; 2] {
                self.drag.owed = 0.0;
            }
        }
        if self.follow
            && let Some(train) = live.train()
        {
            self.view.follow(train);
        }
        self.view.update(seconds);
        let layout = Layout::new(size, &self.rows, self.art.face(13, size.1 as f32).1);
        if let Some(part) = self.held
            && layout.part_at(self.pointer, &self.scroll, live.train().is_some()) == Some(part)
        {
            self.repeat -= seconds;
            while self.repeat < 0.0 {
                self.repeat += REPEAT;
                self.step(part, &layout);
            }
        }
        self.scroll.update(seconds, &layout);
    }

    /// An arrow of a bar moves it by one.
    fn step(&mut self, part: Part, layout: &Layout) {
        match part {
            Part::ListUp => self.scroll.first = self.scroll.first.saturating_sub(1),
            Part::ListDown => {
                self.scroll.first = (self.scroll.first + 1).min(layout.last_first());
            }
            Part::ZoomUp => self.zoom_to((self.zoom_percent() - 1.0) / 100.0),
            Part::ZoomDown => self.zoom_to((self.zoom_percent() + 1.0) / 100.0),
            _ => {}
        }
    }

    /// A mouse button went down.
    pub fn press(&mut self, click: Click, size: (u32, u32), live: &Live) {
        let layout = Layout::new(size, &self.rows, self.art.face(13, size.1 as f32).1);
        if let Some(part) = layout.part_at(self.pointer, &self.scroll, live.train().is_some()) {
            if click == Click::Left {
                self.held = Some(part);
                self.repeat = REPEAT;
                match part {
                    Part::Row(row) => self.select(row),
                    Part::ListBar => self.scroll.first = layout.first_at(self.pointer[1]),
                    Part::ZoomBar => self.zoom_to(layout.zoom_at(self.pointer[1])),
                    part => self.step(part, &layout),
                }
            }
            return;
        }
        self.list_focused = false;
        if !self.drag.left && !self.drag.right {
            self.drag.last = self.pointer;
            self.drag.speed = [0.0; 2];
            self.drag.owed = 0.0;
        }
        match click {
            Click::Left => self.drag.left = true,
            Click::Right => self.drag.right = true,
        }
    }

    /// A mouse button went up. `control` is held or not.
    pub fn release(
        &mut self,
        click: Click,
        control: bool,
        size: (u32, u32),
        live: &Live,
    ) -> Option<Reply> {
        if click == Click::Left
            && let Some(part) = self.held.take()
        {
            let layout = Layout::new(size, &self.rows, self.art.face(13, size.1 as f32).1);
            let on = layout.part_at(self.pointer, &self.scroll, live.train().is_some());
            if on != Some(part) {
                return None;
            }
            match part {
                Part::Button(Button::Back) => return Some(Reply::Close),
                Part::Button(Button::ShowTask) => self.go_to_task(),
                Part::Button(Button::CentrePlayer) => self.follow_train(live),
                _ => {}
            }
            return None;
        }
        let other_held = match click {
            Click::Left => {
                if !std::mem::take(&mut self.drag.left) {
                    return None;
                }
                self.drag.right
            }
            Click::Right => {
                self.drag.right = false;
                self.drag.left
            }
        };
        if !other_held && std::mem::take(&mut self.drag.moved) {
            return None;
        }
        if click == Click::Right {
            return Some(Reply::Close);
        }
        if other_held {
            return None;
        }
        if control {
            let place = self.view.place(self.pointer);
            self.view.fly(place, self.view.width());
            return None;
        }
        self.points_at(live, self.pointer).map(Reply::Switch)
    }

    /// The pointer is now at `at`, pixels from the top left.
    pub fn point(&mut self, at: [f64; 2], size: (u32, u32)) {
        self.pointer = at;
        if let Some(part @ (Part::ListBar | Part::ZoomBar)) = self.held {
            let layout = Layout::new(size, &self.rows, self.art.face(13, size.1 as f32).1);
            if part == Part::ListBar {
                self.scroll.first = layout.first_at(at[1]);
            } else {
                self.zoom_to(layout.zoom_at(at[1]));
            }
        }
        if !self.drag.left && !self.drag.right {
            return;
        }
        let moved = [0, 1].map(|axis| at[axis] - self.drag.last[axis]);
        if !self.drag.moved {
            self.follow = false;
            self.drag.moved = moved[0].abs() + moved[1].abs() > 2.0;
        }
        if self.drag.moved {
            for (speed, moved) in self.drag.speed.iter_mut().zip(moved) {
                *speed += (moved - *speed) * 0.5;
            }
            self.view.pan(moved);
            self.drag.last = at;
        }
    }

    /// The wheel was turned, away from the player if `notches` is above 0.
    pub fn wheel(&mut self, notches: f32) {
        if notches != 0.0 {
            let times = WHEEL[usize::from(notches > 0.0)];
            self.view.zoom(times, self.pointer);
        }
    }

    fn zoom_to(&mut self, fraction: f64) {
        self.view.set_zoom_fraction(fraction);
    }

    /// Where the thumb of the zoom bar is, 0 to 100.
    fn zoom_percent(&self) -> f64 {
        (self.view.zoom_fraction() * 100.0 + 0.5).floor()
    }

    /// The shape of the pointer.
    pub fn pointer(&self, control: bool, size: (u32, u32), live: &Live) -> Pointer {
        let layout = Layout::new(size, &self.rows, self.art.face(13, size.1 as f32).1);
        let on = layout.part_at(self.pointer, &self.scroll, live.train().is_some());
        if on.is_none() && self.points_at(live, self.pointer).is_some() {
            Pointer::Lever
        } else if control {
            Pointer::Cross
        } else {
            Pointer::Arrow
        }
    }
}

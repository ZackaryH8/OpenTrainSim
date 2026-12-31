//! The game's F1 window over the drive, which goes on under it (spec: `task-list.md`): the
//! scenario's name and briefing, the stops and other tasks with their times, and beside them
//! buttons for what can be done where the train is.
//!
//! `draw` draws it in the game's look and `modern` in the interface's own; each notes where
//! everything is, so that the mouse is tested against exactly what is on the screen. `flow`
//! breaks its texts into lines.

mod draw;
mod flow;
pub(crate) mod modern;
#[cfg(test)]
mod tests;

use std::path::Path;

use render::{Camera, Overlay, Renderer};

use crate::frontend::{Frontend, Pen, Rect, Sheet};
use crate::route_map::Live;
use crate::route_map::tasks::{self, Row, Words};
use crate::target_sign::TargetSign;

/// The width of the window, in its own units.
pub const WIDTH: f32 = 320.0;
/// Seconds between two looks at what the buttons can do.
const LOOK: f64 = 0.25;
/// Units a notch of the wheel moves the briefing.
const BRIEFING_STEP: f32 = 34.0;

/// What the scenario says of itself.
#[derive(Debug, Clone)]
pub struct About<'a> {
    pub name: &'a str,
    pub briefing: &'a [String],
    /// Seconds since midnight.
    pub start: f64,
    /// The messages that can be played again, oldest first.
    pub messages: Vec<String>,
}

/// What a button does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Nothing,
    LoadPassengers,
    LoadFreight,
    Unload,
    Pass { behind: bool },
    Couple,
    Uncouple,
    Points { behind: bool },
    ChangeCab,
    Wait,
    Refuel,
}

impl Action {
    /// The key of its name in the game's words.
    fn name(self) -> &'static str {
        match self {
            Self::Nothing => "ctxt_none",
            Self::LoadPassengers => "ctxt_load_passengers",
            Self::LoadFreight => "ctxt_load_freight",
            Self::Unload => "ctxt_unload_freight",
            Self::Pass { behind: false } => "ctxt_request_spad_ahead",
            Self::Pass { behind: true } => "ctxt_request_spad_behind",
            Self::Couple => "ctxt_couple_wagons",
            Self::Uncouple => "ctxt_uncouple_wagons",
            Self::Points { behind: false } => "ctxt_switch_junction_ahead",
            Self::Points { behind: true } => "ctxt_switch_junction_behind",
            Self::ChangeCab => "ctxt_cycle_cabs",
            Self::Wait => "ctxt_stop_at_destination",
            Self::Refuel => "ctxt_load_fuel",
        }
    }
}

/// A button, which only works while it is `enabled`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Offer {
    pub action: Action,
    pub enabled: bool,
}

/// What a click asks of the game.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reply {
    Close,
    /// Show this target as the next stop: its instruction, and which of its targets.
    Pick((usize, usize)),
    Do(Action),
    /// Play one of the kept messages again.
    Play(usize),
}

/// What the pointer can be on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    /// Nothing, but not the drive either.
    Panel,
    Close,
    Briefing,
    List,
    Row(usize),
    Message(usize),
    Up,
    Down,
    /// The bar the list is scrolled by.
    Bar,
    Offer(usize),
}

/// How far something is scrolled, pixels, and how far it can be.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Scroll {
    at: f32,
    most: f32,
}

impl Scroll {
    fn by(&mut self, pixels: f32) {
        self.at = (self.at + pixels).clamp(0.0, self.most);
    }

    /// There is this much now, of which `room` shows.
    fn fit(&mut self, all: f32, room: f32) {
        self.most = (all - room).max(0.0);
        self.at = self.at.min(self.most);
    }
}

/// How every target of every instruction had gone, and which was next.
type Progress = (Vec<Vec<Option<bool>>>, Option<(usize, usize)>);

pub struct TaskList {
    front: Frontend,
    words: Words,
    open: bool,
    rows: Vec<Row>,
    /// How the targets had gone when `rows` was made, and which was next.
    made_from: Option<Progress>,
    selected: Option<usize>,
    /// A row has been clicked since the list opened.
    focused: bool,
    /// Bring the selected row into view when it is next drawn.
    seek: bool,
    offers: Vec<Offer>,
    briefing: Scroll,
    list: Scroll,
    /// The top and end of each row, pixels from the top of the first.
    spans: Vec<[f32; 2]>,
    /// Where the parts were last drawn, the topmost last.
    parts: Vec<(Rect, Part)>,
    /// Pixels per unit when last drawn.
    scale: f32,
    pointer: [f32; 2],
    /// The bar of the list is held.
    dragging: bool,
    /// Seconds since it opened, and until the buttons are looked at again.
    clock: f64,
    wait: f64,
}

impl TaskList {
    /// `game` is the game's folder.
    pub fn new(game: &Path, overlay: &mut Overlay, renderer: &Renderer) -> Self {
        let sheets = [
            Sheet::Frontend,
            Sheet::Highlight,
            Sheet::Backgrounds,
            Sheet::Actions,
            Sheet::Close,
            Sheet::Targets,
        ];
        let front = Frontend::load(game, &sheets, overlay, renderer);
        Self::with(front, Words::open(game))
    }

    fn with(front: Frontend, words: Words) -> Self {
        Self {
            front,
            words,
            open: false,
            rows: Vec::new(),
            made_from: None,
            selected: None,
            focused: false,
            seek: false,
            offers: Vec::new(),
            briefing: Scroll::default(),
            list: Scroll::default(),
            spans: Vec::new(),
            parts: Vec::new(),
            scale: 1.0,
            pointer: [-1.0; 2],
            dragging: false,
            clock: 0.0,
            wait: 0.0,
        }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn toggle(&mut self) {
        self.open = !self.open;
        self.made_from = None;
        self.focused = false;
        self.dragging = false;
        self.parts.clear();
        self.clock = 0.0;
        self.wait = 0.0;
    }

    /// Puts the list away for a map or a menu. It is made again when it shows.
    pub fn hide(&mut self) {
        self.made_from = None;
        self.dragging = false;
    }

    /// `seconds` have passed. True if the list now marks the current target anew, as when it
    /// opens: a stop picked before is then forgotten.
    pub fn update(&mut self, seconds: f64, live: &Live) -> bool {
        self.clock += seconds;
        self.wait -= seconds;
        let Some(timetable) = live.timetable else {
            self.rows.clear();
            self.selected = None;
            return false;
        };
        let results = timetable.progress().map(|(_, results)| results.to_vec());
        let now = Some((results.collect(), timetable.next()));
        if self.made_from == now {
            return false;
        }
        let anew = (self.made_from.as_ref()).is_none_or(|(_, next)| *next != timetable.next());
        self.made_from = now;
        self.rows = tasks::rows(
            timetable.progress(),
            &live.chart.places,
            &live.service,
            &self.words,
            true,
        );
        let next = timetable.next();
        self.selected = self
            .rows
            .iter()
            .position(|row| next == Some((row.instruction, row.target)));
        self.seek = true;
        anew
    }

    /// Fits rows of these `heights` into `room` pixels of the list, and returns the top and
    /// end of each from the top of the first.
    fn place_rows(&mut self, heights: &[f32], room: f32) -> Vec<[f32; 2]> {
        let mut top = 0.0;
        let spans: Vec<_> = heights
            .iter()
            .map(|tall| {
                let from = top;
                top += tall;
                [from, top]
            })
            .collect();
        let mut list = self.list;
        self.seek_in(&mut list, &spans, room);
        self.list = list;
        self.spans.clone_from(&spans);
        spans
    }

    /// Fits `scroll` to rows at `spans` in `room` pixels, and brings the selected one into
    /// view if it is to.
    fn seek_in(&self, scroll: &mut Scroll, spans: &[[f32; 2]], room: f32) {
        scroll.fit(spans.last().map_or(0.0, |&[_, end]| end), room);
        if self.seek
            && let Some(&[from, to]) = self.selected.and_then(|row| spans.get(row))
        {
            // As little as shows all of it.
            let least = (to - room).max(0.0);
            scroll.at = scroll.at.clamp(least.min(from), from).min(scroll.most);
        }
    }

    /// Whether it is time to give it the buttons again.
    pub fn wants_offers(&mut self) -> bool {
        let due = self.wait <= 0.0;
        if due {
            self.wait = LOOK;
        }
        due
    }

    pub fn set_offers(&mut self, offers: Vec<Offer>) {
        self.offers = offers;
    }

    fn part(&self) -> Option<Part> {
        let [px, py] = self.pointer;
        let on =
            |&&([x, y, w, h], _): &&(Rect, Part)| px >= x && py >= y && px < x + w && py < y + h;
        self.parts.iter().rev().find(on).map(|&(_, part)| part)
    }

    /// Draws the sign over the place of a target, as `camera` sees it: the game's own if
    /// `classic`, or else in our style.
    pub fn draw_sign(
        &self,
        overlay: &mut Overlay,
        sign: &TargetSign,
        camera: &Camera,
        size: (u32, u32),
        scale: f32,
        classic: bool,
    ) {
        let front = &self.front;
        let unit = |unit| self.words.get(&format!("corelibrary_units_{unit}"));
        if classic {
            sign.draw(&mut Pen { overlay, front }, camera, size, scale, unit);
        } else {
            sign.draw_modern(overlay, camera, size, WIDTH * scale, scale, unit);
        }
    }

    /// Whether the pointer is on the window or a button.
    pub fn covers(&self) -> bool {
        self.open && (self.dragging || self.part().is_some())
    }

    /// The pointer is now at `at`, pixels from the top left.
    pub fn point(&mut self, at: [f64; 2]) {
        self.pointer = at.map(|at| at as f32);
        if self.dragging {
            self.drag();
        }
    }

    /// Scrolls the list so that the thumb is under the pointer.
    fn drag(&mut self) {
        let bar = self.parts.iter().find(|(_, part)| *part == Part::Bar);
        if let Some(&([_, top, _, tall], _)) = bar {
            let thumb = draw::THUMB * self.scale;
            let share = (self.pointer[1] - top - thumb / 2.0) / (tall - thumb).max(1.0);
            self.list.at = share.clamp(0.0, 1.0) * self.list.most;
        }
    }

    /// The left button goes down on the window.
    pub fn press(&mut self) -> Option<Reply> {
        match self.part()? {
            Part::Close => return Some(Reply::Close),
            Part::Row(row) => return self.pick(row).map(Reply::Pick),
            Part::Offer(at) => {
                let offer = self.offers.get(at).filter(|offer| offer.enabled)?;
                // What it did may change them.
                self.wait = 0.0;
                return Some(Reply::Do(offer.action));
            }
            Part::Message(at) => return Some(Reply::Play(at)),
            Part::Up => self.step(-1),
            Part::Down => self.step(1),
            Part::Bar => {
                self.dragging = true;
                self.drag();
            }
            Part::Panel | Part::Briefing | Part::List => {}
        }
        None
    }

    /// Selects a row, and returns its instruction and which of its targets it is.
    pub fn pick(&mut self, row: usize) -> Option<(usize, usize)> {
        self.selected = Some(row);
        self.focused = true;
        self.clock = 0.0;
        let row = self.rows.get(row)?;
        Some((row.instruction, row.target))
    }

    pub fn release(&mut self) {
        self.dragging = false;
    }

    /// The wheel has turned, up if over 0.
    pub fn wheel(&mut self, notches: f32) {
        match self.part() {
            Some(Part::Briefing) => self.briefing.by(-notches * BRIEFING_STEP * self.scale),
            Some(
                Part::List | Part::Row(_) | Part::Message(_) | Part::Up | Part::Down | Part::Bar,
            ) => {
                self.step(if notches > 0.0 { -1 } else { 1 });
            }
            _ => {}
        }
    }

    /// Moves the list on by a row, to where one starts.
    fn step(&mut self, rows: i32) {
        const NEAR: f32 = 0.5;
        let at = self.list.at;
        let mut tops = self.spans.iter().map(|&[top, _]| top);
        let to = if rows > 0 {
            tops.find(|&top| top > at + NEAR)
        } else {
            tops.rev().find(|&top| top < at - NEAR)
        };
        if let Some(to) = to {
            self.list.by(to - at);
        }
    }
}

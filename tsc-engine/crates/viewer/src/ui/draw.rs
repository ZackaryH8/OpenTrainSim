//! The look of the interface, and the few shapes it is made of. Everything clickable is noted
//! as it is drawn, so that the mouse is tested against exactly what is on the screen.

use render::Overlay;

pub type Colour = [f32; 4];
/// Left, top, width, height in pixels.
pub type Area = [f32; 4];

pub const BACK: Colour = [0.063, 0.071, 0.078, 1.0];
pub const PANEL: Colour = [0.094, 0.106, 0.118, 1.0];
pub const RAISED: Colour = [0.137, 0.153, 0.169, 1.0];
pub const HOVER: Colour = [0.180, 0.200, 0.220, 1.0];
pub const LINE: Colour = [0.190, 0.208, 0.228, 1.0];
pub const TEXT: Colour = [0.910, 0.918, 0.925, 1.0];
pub const DIM: Colour = [0.560, 0.592, 0.624, 1.0];
/// The one accent, the amber of a signal lamp.
pub const ACCENT: Colour = [0.961, 0.675, 0.118, 1.0];
pub const ON_ACCENT: Colour = [0.078, 0.063, 0.031, 1.0];
pub const BAD: Colour = [0.937, 0.325, 0.314, 1.0];

/// What a click on something does.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Hit {
    Row(usize, usize),
    Search(usize),
    /// A column's list, for the wheel; clicking between rows does nothing.
    List(usize),
    Drive,
    Tab(super::setup::Tab),
    /// Earlier or later in one of the train filters.
    TrainFilter(usize, i32),
    /// Flips the trains between A-Z and Z-A.
    TrainSort,
    /// Opens or closes the loco group of this train.
    Group(usize),
    /// The next or previous order for the scenarios.
    ScenarioSort(i32),
    /// Flips the scenarios between ascending and descending.
    ScenarioOrder,
    /// Earlier or later.
    Time(i32),
    Season(i32),
    Resume,
    Save,
    /// Goes on from the saved game of the scenario picked.
    Saved,
    Setup,
    Settings,
    Controls,
    Quit,
    /// The update button.
    Update,
    Back,
    /// Opens the screen that asks for the game's folder.
    Folder,
    Browse,
    UseFolder,
    /// Leaves the folder screen.
    Leave,
    /// A settings row, one step down or up.
    Change(usize, i32),
}

pub struct Canvas<'a> {
    pub overlay: &'a mut Overlay,
    pub hits: &'a mut Vec<(Area, Hit)>,
    pub pointer: [f32; 2],
    /// Pixels to a layout unit.
    pub scale: f32,
}

pub fn within([x, y, w, h]: Area, [px, py]: [f32; 2]) -> bool {
    px >= x && px < x + w && py >= y && py < y + h
}

impl Canvas<'_> {
    pub fn fill(&mut self, [x, y, w, h]: Area, colour: Colour) {
        self.overlay.rect(x, y, w, h, colour);
    }

    pub fn card(&mut self, [x, y, w, h]: Area, colour: Colour) {
        let radius = 4.0 * self.scale;
        self.overlay.round_rect(x, y, w, h, radius, colour);
    }

    pub fn hovered(&self, area: Area) -> bool {
        within(area, self.pointer)
    }

    pub fn hit(&mut self, area: Area, hit: Hit) {
        self.hits.push((area, hit));
    }

    /// `size` is in layout units, like everything passed to `s`.
    pub fn text(&mut self, x: f32, y: f32, size: f32, colour: Colour, text: &str) -> f32 {
        self.overlay.text(x, y, size * self.scale, colour, text)
    }

    pub fn bold(&mut self, x: f32, y: f32, size: f32, colour: Colour, text: &str) -> f32 {
        self.overlay.bold(x, y, size * self.scale, colour, text)
    }

    pub fn width(&self, size: f32, text: &str) -> f32 {
        self.overlay.text_width(size * self.scale, text)
    }

    pub fn bold_width(&self, size: f32, text: &str) -> f32 {
        self.overlay.bold_width(size * self.scale, text)
    }

    /// `text` cut short with an ellipsis if it is wider than `room` pixels.
    pub fn fit(&self, size: f32, room: f32, text: &str) -> String {
        if self.width(size, text) <= room {
            return text.to_owned();
        }
        let room = room - self.width(size, "...");
        let mut short = text.to_owned();
        while short.pop().is_some() && self.width(size, &short) > room {}
        short.truncate(short.trim_end().len());
        short + "..."
    }

    /// `text` broken into lines no wider than `room` pixels, at spaces and its own line ends.
    pub fn wrap(&self, size: f32, room: f32, text: &str) -> Vec<String> {
        let mut lines = Vec::new();
        for paragraph in text.lines() {
            let mut line = String::new();
            for word in paragraph.split_whitespace() {
                let longer = if line.is_empty() {
                    word.to_owned()
                } else {
                    format!("{line} {word}")
                };
                if self.width(size, &longer) <= room || line.is_empty() {
                    line = longer;
                } else {
                    lines.push(std::mem::replace(&mut line, word.to_owned()));
                }
            }
            lines.push(line);
        }
        while lines.last().is_some_and(String::is_empty) {
            lines.pop();
        }
        lines
    }

    /// Layout units as pixels.
    pub fn s(&self, units: f32) -> f32 {
        units * self.scale
    }

    pub fn button(&mut self, area: Area, label: &str, hit: Hit, primary: bool) {
        let hovered = self.hovered(area);
        let (back, text) = match (primary, hovered) {
            (true, false) => (ACCENT, ON_ACCENT),
            (true, true) => ([1.0, 0.75, 0.25, 1.0], ON_ACCENT),
            (false, false) => (RAISED, TEXT),
            (false, true) => (HOVER, TEXT),
        };
        self.card(area, back);
        let [x, y, w, h] = area;
        let size = if primary { 18.0 } else { 15.0 };
        let width = self.bold_width(size, label);
        let top = y + (h - self.s(size * 1.15)) / 2.0;
        self.bold(x + (w - width) / 2.0, top, size, text, label);
        self.hit(area, hit);
    }

    /// `label  [<] value [>]` in `area`.
    pub fn stepper(&mut self, area: Area, value: &str, less: Hit, more: Hit) {
        let [x, y, w, h] = area;
        self.card(area, RAISED);
        let end = h;
        for (at, label, hit) in [(x, "<", less), (x + w - end, ">", more)] {
            let button = [at, y, end, h];
            if self.hovered(button) {
                self.card(button, HOVER);
            }
            let width = self.width(16.0, label);
            let top = y + (h - self.s(18.0)) / 2.0;
            self.text(at + (end - width) / 2.0, top, 16.0, DIM, label);
            self.hit(button, hit);
        }
        let value = self.fit(14.0, w - 2.0 * end, value);
        let width = self.width(14.0, &value);
        let top = y + (h - self.s(16.0)) / 2.0;
        self.text(x + (w - width) / 2.0, top, 14.0, TEXT, &value);
    }
}

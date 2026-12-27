//! Draws the window as the game's `TaskList.dlg` and `TaskListItem.dlg` lay it out, and the
//! buttons of `ContextualIcons.dlg` down the right edge.
//!
//! ASSUMPTION(Q114): the window grows with the screen as the HUD does, and a briefing taller than
//! the room the game's layout has for it is scrolled with the wheel.

use render::Overlay;

use super::flow::{Colour, flow};
use super::{About, Action, Part, TaskList};
use crate::frontend::{Face, Pen, Rect, Sheet, Uv};
use crate::popup::wrap;
use crate::route_map::tasks::{Row, State};

const WHITE: Colour = [1.0; 4];
/// The name of a place.
const PLACE: Colour = [0.9, 0.71, 0.0, 1.0];
/// The words and the number of a task that is over.
const OVER: Colour = [0.25, 0.25, 0.25, 1.0];
const OVER_NUMBER: Colour = [0.4, 0.4, 0.4, 1.0];
const LINE: Colour = [189.0 / 255.0, 189.0 / 255.0, 189.0 / 255.0, 1.0];
/// Of a tick or a cross, and of a button that does not work now.
const MARK: Colour = [1.0, 1.0, 1.0, 60.0 / 128.0];
const DISABLED: Colour = [1.0, 1.0, 1.0, 0.5];

const FRAME: Uv = [0.0, 0.0, 0.3125, 1.0];
const INSIDE: Uv = [0.3125, 0.0, 0.626_95, 1.0];
/// The cross that closes it, plain and under the pointer.
const CLOSE: [Uv; 2] = [
    [0.003_91, 0.867_19, 0.028_32, 0.916_02],
    [0.030_27, 0.867_19, 0.054_69, 0.916_02],
];
const TICK: Uv = [0.006_84, 0.874_02, 0.025_39, 0.892_58];
const CROSS: Uv = [0.034_18, 0.874_02, 0.052_73, 0.892_58];
const UP: Uv = [0.036_13, 0.926_76, 0.073_24, 0.963_87];
const DOWN: Uv = [0.0, 0.926_76, 0.037_11, 0.963_87];
const BAR: Uv = [0.072_27, 0.939_45, 0.106_45, 0.951_17];
const THUMB_PICTURE: Uv = [0.041_5, 0.968_75, 0.067_87, 0.994_14];

/// The size of the window, and of the part with everything but the names in it.
const SIZE: [f32; 2] = [super::WIDTH, 546.0];
const CONTENT: Rect = [16.0, 86.0, 288.0, 413.0];
/// The most the briefing takes, and what is between it and the list.
const BRIEFING: f32 = 150.0;
const BETWEEN: f32 = 60.0;
const ROW: [f32; 2] = [256.0, 44.0];
pub const THUMB: f32 = 24.0;
const BUTTON: f32 = 80.0;

/// Where an action's picture is: column and row of the sheet.
fn picture(action: Action) -> Uv {
    let [column, row] = match action {
        Action::Nothing => [0, 0],
        Action::LoadPassengers => [2, 0],
        Action::LoadFreight => [3, 0],
        Action::Unload => [4, 0],
        Action::Pass { behind: false } => [5, 0],
        Action::Pass { behind: true } => [0, 1],
        Action::Couple => [1, 1],
        Action::Uncouple => [2, 1],
        Action::Points { behind: false } => [3, 1],
        Action::Points { behind: true } => [4, 1],
        Action::ChangeCab => [3, 3],
        Action::Wait => [1, 3],
        Action::Refuel => [1, 2],
    };
    // Each is 80 pixels wide with 5 to the next, on a sheet of 512.
    let start = |at: u8| (3.0 + 85.0 * f32::from(at)) / 512.0;
    let (left, top, side) = (start(column), start(row), BUTTON / 512.0);
    [left, top, left + side, top + side]
}

/// What a row says, by colour.
fn sentence<'a>(row: &'a Row, times: &'a str) -> [(&'a str, Colour); 4] {
    let (words, place) = match row.state {
        State::Pending => (WHITE, PLACE),
        State::Success | State::Failed => (OVER, OVER),
    };
    let [before, after] = &row.around;
    [
        (before, words),
        (&row.place, place),
        (after, words),
        (times, words),
    ]
}

fn within(parent: Rect, [x, y, w, h]: Rect, s: f32) -> Rect {
    [parent[0] + x * s, parent[1] + y * s, w * s, h * s]
}

impl TaskList {
    pub fn draw(&mut self, overlay: &mut Overlay, about: &About, size: (u32, u32), scale: f32) {
        // A low window shrinks it rather than cutting it off.
        let s = scale.min(size.1 as f32 / SIZE[1]);
        self.scale = s;
        let mut parts = Vec::new();
        let mut list = self.list;
        let mut briefing = self.briefing;
        let hovered = self.part();
        let mut pen = Pen {
            overlay,
            front: &self.front,
        };
        let face = |number| self.front.face(number, s);

        let window = [0.0, 0.0, SIZE[0] * s, SIZE[1] * s];
        parts.push((window, Part::Panel));
        pen.sprite(Sheet::Backgrounds, FRAME, window, WHITE);
        let inside = within(window, [8.0, 41.0, 305.0, 463.0], s);
        pen.sprite(Sheet::Backgrounds, INSIDE, inside, WHITE);
        let title = within(window, [10.0, 0.0, 297.0, 34.0], s);
        let name = pen.shortened(face(4), title[2], about.name);
        pen.text(face(4), title, 0.0, WHITE, &name);
        let close = within(window, [289.0, 514.0, 23.0, 23.0], s);
        let lit = usize::from(hovered == Some(Part::Close));
        pen.sprite(Sheet::Close, CLOSE[lit], close, WHITE);
        parts.push((close, Part::Close));
        let heading = within(window, [17.0, 52.0, 285.0, 27.0], s);
        pen.text(face(14), heading, 0.5, WHITE, self.words.get("briefing"));

        let content = within(window, CONTENT, s);
        let body = face(2);
        let mut lines = Vec::new();
        for paragraph in about.briefing {
            let words = |line: &str| pen.width(body, line);
            lines.extend(wrap(paragraph, content[2], words));
        }
        let all = lines.len() as f32 * body.1;
        let tall = all.min(BRIEFING * s);
        briefing.fit(all, tall);
        let area = [content[0], content[1], content[2], tall];
        parts.push((area, Part::Briefing));
        // The tails of the last line hang a little below it.
        let shown = [area[0], area[1], area[2], tall + 3.0 * s];
        pen.clipped(shown, |pen| {
            for (index, line) in lines.iter().enumerate() {
                let top = area[1] - briefing.at + index as f32 * body.1;
                if top + body.1 > area[1] && top < area[1] + tall {
                    pen.text(body, [area[0], top, area[2], body.1], 0.0, WHITE, line);
                }
            }
        });

        let under = [content[0], content[1] + tall, content[2], 0.0];
        let [x, y, w, h] = within(under, [0.0, 9.0, 288.0, 2.0], s);
        pen.overlay.rect(x, y, w, h, LINE);
        let heading = within(under, [0.0, 26.0, 288.0, 28.0], s);
        pen.text(face(14), heading, 0.5, WHITE, self.words.get("task_list"));
        let area = [
            content[0],
            under[1] + BETWEEN * s,
            content[2],
            content[3] - tall - BETWEEN * s,
        ];
        parts.push((area, Part::List));
        let spans = self.draw_list(&mut pen, about, area, &mut list, &mut parts);

        let mut hint = None;
        for (index, offer) in self.offers.iter().enumerate() {
            let side = BUTTON * s;
            let to = [size.0 as f32 - side, index as f32 * side, side, side];
            let tint = if offer.enabled { WHITE } else { DISABLED };
            pen.sprite(Sheet::Actions, picture(offer.action), to, tint);
            let part = Part::Offer(index);
            if hovered == Some(part) {
                hint = Some((to, self.words.get(offer.action.name())));
            }
            parts.push((to, part));
        }
        if let Some((beside, text)) = hint {
            let face = face(4);
            let wide = pen.width(face, text) + 20.0 * s;
            let tall = 36.0 * s;
            let top = beside[1] + (beside[3] - tall) / 2.0;
            let area = [beside[0] - wide, top, wide, tall];
            pen.shade(area);
            pen.text(face, area, 0.5, WHITE, text);
        }
        (self.list, self.briefing, self.parts) = (list, briefing, parts);
        self.spans = spans;
        self.seek = false;
    }

    fn draw_list(
        &self,
        pen: &mut Pen,
        about: &About,
        area: Rect,
        scroll: &mut super::Scroll,
        parts: &mut Vec<(Rect, Part)>,
    ) -> Vec<[f32; 2]> {
        let s = self.scale;
        let mut top = 0.0;
        let mut spans = Vec::new();
        let mut texts = Vec::new();
        for row in &self.rows {
            let face = self.row_face(row);
            let times = row
                .times
                .map(|times| format!(" {}", self.words.times(about.start, times)));
            let parts = sentence(row, times.as_deref().unwrap_or_default());
            let lines = flow(&parts, 184.0 * s, |text| pen.width(face, text));
            let tall = (lines.len() as f32 * face.1 + 5.0 * s).max(ROW[1] * s);
            texts.push(lines);
            spans.push([top, top + tall]);
            top += tall;
        }
        // The messages to play again come after the tasks.
        for _ in &about.messages {
            spans.push([top, top + ROW[1] * s]);
            top += ROW[1] * s;
        }
        scroll.fit(top, area[3]);
        if self.seek
            && let Some(&[from, to]) = self.selected.and_then(|row| spans.get(row))
        {
            // As little as shows all of it.
            let least = (to - area[3]).max(0.0);
            scroll.at = scroll.at.clamp(least.min(from), from).min(scroll.most);
        }
        pen.clipped(area, |pen| {
            for (index, row) in self.rows.iter().enumerate() {
                let [from, to] = spans[index].map(|at| area[1] + at - scroll.at);
                if to <= area[1] || from >= area[1] + area[3] {
                    continue;
                }
                let place = [area[0], from, ROW[0] * s, to - from];
                if self.selected == Some(index) {
                    pen.highlight(place, self.glow());
                }
                let pending = row.state == State::Pending;
                let colour = if pending { WHITE } else { OVER_NUMBER };
                let number = within(place, [0.0, 0.0, 40.0, 44.0], s);
                let face = self.front.face(6, s);
                pen.text(face, number, 0.5, colour, &(index + 1).to_string());
                let face = self.row_face(row);
                for (line, pieces) in texts[index].iter().enumerate() {
                    for piece in pieces {
                        let left = place[0] + 40.0 * s + piece.left;
                        let at = [left, from + line as f32 * face.1, 0.0, face.1];
                        pen.text(face, at, 0.0, piece.colour, &piece.text);
                    }
                }
                let mark = within(place, [231.0, 13.0, 19.0, 19.0], s);
                match row.state {
                    State::Pending => {}
                    State::Success => pen.sprite(Sheet::Frontend, TICK, mark, MARK),
                    State::Failed => pen.sprite(Sheet::Frontend, CROSS, mark, MARK),
                }
                // Only what shows of it can be clicked.
                let shown = [from.max(area[1]), to.min(area[1] + area[3])];
                let visible = [place[0], shown[0], place[2], shown[1] - shown[0]];
                parts.push((visible, Part::Row(index)));
            }
            let rows = self.rows.len();
            for (index, message) in about.messages.iter().enumerate() {
                let [from, to] = spans[rows + index].map(|at| area[1] + at - scroll.at);
                if to <= area[1] || from >= area[1] + area[3] {
                    continue;
                }
                let shown = [from.max(area[1]), to.min(area[1] + area[3])];
                let visible = [area[0], shown[0], ROW[0] * s, shown[1] - shown[0]];
                if self.part() == Some(Part::Message(index)) {
                    pen.highlight(visible, self.glow());
                }
                let face = self.front.face(4, s);
                let text = [area[0] + 40.0 * s, from, 200.0 * s, ROW[1] * s];
                let message = pen.shortened(face, text[2], message);
                pen.text(face, text, 0.0, PLACE, &message);
                parts.push((visible, Part::Message(index)));
            }
        });
        if scroll.most > 0.0 {
            draw_bar(pen, area, scroll, s, parts);
        }
        spans
    }

    fn row_face(&self, row: &Row) -> Face {
        let number = if row.state == State::Pending { 4 } else { 3 };
        self.front.face(number, self.scale)
    }

    /// How strong the light behind the selected row is; it breathes once a row was clicked.
    fn glow(&self) -> f32 {
        if !self.focused {
            return 40.0 / 128.0;
        }
        let turn = (self.clock * 1.5).fract() * std::f64::consts::TAU;
        (70.0 + 58.0 * (turn.cos() as f32 + 1.0) / 2.0) / 128.0
    }
}

fn draw_bar(
    pen: &mut Pen,
    area: Rect,
    scroll: &super::Scroll,
    s: f32,
    parts: &mut Vec<(Rect, Part)>,
) {
    let side = 32.0 * s;
    let left = area[0] + ROW[0] * s;
    let up = [left, area[1], side, side];
    let down = [left, area[1] + area[3] - side, side, side];
    let bar = [left, area[1] + side, side, area[3] - 2.0 * side];
    pen.sprite(Sheet::Frontend, BAR, bar, WHITE);
    pen.sprite(Sheet::Frontend, UP, up, WHITE);
    pen.sprite(Sheet::Frontend, DOWN, down, WHITE);
    let thumb = THUMB * s;
    let top = bar[1] + scroll.at / scroll.most * (bar[3] - thumb);
    let to = [left + 4.0 * s, top, thumb, thumb];
    pen.sprite(Sheet::Frontend, THUMB_PICTURE, to, WHITE);
    parts.extend([(up, Part::Up), (down, Part::Down), (bar, Part::Bar)]);
}

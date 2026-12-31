//! The task list and its buttons in the interface's own style. They hold and do what the game's
//! do ([`super::draw`]), and look like the HUD and the messages.

use render::Overlay;

use super::flow::{Colour, flow};
use super::{About, Part, TaskList};
use crate::frontend::Rect;
use crate::popup::wrap;
use crate::route_map::tasks::State;

pub(crate) const PANEL: Colour = [0.055, 0.063, 0.072, 0.94];
const RAISED: Colour = [0.137, 0.153, 0.169, 0.94];
const HOVER: Colour = [0.180, 0.200, 0.220, 0.96];
const LINE: Colour = [0.21, 0.23, 0.25, 1.0];
pub(crate) const TEXT: Colour = [0.93, 0.94, 0.95, 1.0];
pub(crate) const DIM: Colour = [0.57, 0.60, 0.64, 1.0];
pub(crate) const ACCENT: Colour = [0.961, 0.675, 0.118, 1.0];
const GOOD: Colour = [0.373, 0.761, 0.475, 1.0];
const BAD: Colour = [0.937, 0.325, 0.314, 1.0];
/// The words of a button that does not work now.
const OFF: Colour = [DIM[0], DIM[1], DIM[2], 0.55];

/// The panel: from the corner of the window, and its size.
const EDGE: f32 = 12.0;
const SIZE: [f32; 2] = [super::WIDTH - EDGE, 546.0];
const PAD: f32 = 14.0;
/// The most the briefing takes.
const BRIEFING: f32 = 150.0;
const TEXT_SIZE: f32 = 14.0;
const LINE_TALL: f32 = 19.0;
const ROW: f32 = 44.0;
/// Left of a row's words, for its number.
const NUMBER: f32 = 30.0;
/// Right of them, for how it went.
const MARK: f32 = 50.0;
/// The scroll bar.
const BAR: f32 = 10.0;
/// A button, and the room between two.
const BUTTON: [f32; 3] = [252.0, 36.0, 6.0];

impl TaskList {
    pub fn draw_modern(
        &mut self,
        overlay: &mut Overlay,
        about: &About,
        size: (u32, u32),
        scale: f32,
    ) {
        // A low window shrinks it rather than cutting it off.
        let s = scale.min(size.1 as f32 / (SIZE[1] + 2.0 * EDGE));
        self.scale = s;
        let mut parts = Vec::new();
        let mut briefing = self.briefing;
        let hovered = self.part();

        let [x, y, wide, tall] = [EDGE * s, EDGE * s, SIZE[0] * s, SIZE[1] * s];
        parts.push(([x, y, wide, tall], Part::Panel));
        overlay.round_rect(x, y, wide, tall, 6.0 * s, PANEL);
        overlay.rect(x + 6.0 * s, y, wide - 12.0 * s, 3.0 * s, ACCENT);
        let left = x + PAD * s;
        let inner = wide - 2.0 * PAD * s;

        let close = [x + wide - 38.0 * s, y + 10.0 * s, 28.0 * s, 28.0 * s];
        if hovered == Some(Part::Close) {
            overlay.round_rect(close[0], close[1], close[2], close[3], 4.0 * s, HOVER);
        }
        middle(overlay, close, 18.0 * s, DIM, "×");
        parts.push((close, Part::Close));
        let name = shortened(overlay, 18.0 * s, inner - 30.0 * s, about.name);
        overlay.bold(left, y + 14.0 * s, 18.0 * s, TEXT, &name);

        let mut top = y + 48.0 * s;
        let heading = self.words.get("briefing").to_uppercase();
        overlay.bold(left, top, 11.0 * s, ACCENT, &heading);
        top += 20.0 * s;
        let size_of_text = TEXT_SIZE * s;
        let mut lines = Vec::new();
        for paragraph in about.briefing {
            lines.extend(wrap(paragraph, inner, |line| {
                overlay.text_width(size_of_text, line)
            }));
        }
        let all = lines.len() as f32 * LINE_TALL * s;
        let shown = all.min(BRIEFING * s);
        briefing.fit(all, shown);
        let area = [left, top, inner, shown];
        parts.push((area, Part::Briefing));
        let before = overlay.set_clip(Some(area));
        for (index, line) in lines.iter().enumerate() {
            let at = top - briefing.at + index as f32 * LINE_TALL * s;
            if at + LINE_TALL * s > top && at < top + shown {
                overlay.text(left, at, size_of_text, TEXT, line);
            }
        }
        overlay.set_clip(before);

        top += shown + 10.0 * s;
        overlay.rect(left, top, inner, s.max(1.0), LINE);
        top += 12.0 * s;
        let heading = self.words.get("task_list").to_uppercase();
        overlay.bold(left, top, 11.0 * s, ACCENT, &heading);
        top += 22.0 * s;
        let area = [x + 6.0 * s, top, wide - 12.0 * s, y + tall - 8.0 * s - top];
        parts.push((area, Part::List));
        self.modern_list(overlay, about, area, &mut parts);
        self.modern_buttons(overlay, size.0 as f32, &mut parts);
        (self.briefing, self.parts) = (briefing, parts);
        self.seek = false;
    }

    fn modern_list(
        &mut self,
        overlay: &mut Overlay,
        about: &About,
        area: Rect,
        parts: &mut Vec<(Rect, Part)>,
    ) {
        let s = self.scale;
        let hovered = self.part();
        let text_size = TEXT_SIZE * s;
        let row_wide = area[2] - (BAR + 4.0) * s;
        let room = row_wide - (NUMBER + MARK) * s;
        let mut texts = Vec::new();
        let mut heights = Vec::new();
        for row in &self.rows {
            let (words, place) = match row.state {
                State::Pending => (TEXT, ACCENT),
                State::Success | State::Failed => (DIM, DIM),
            };
            let times = row
                .times
                .map(|times| format!(" {}", self.words.times(about.start, times)))
                .unwrap_or_default();
            let [before, after] = &row.around;
            let said = [
                (before.as_str(), words),
                (row.place.as_str(), place),
                (after.as_str(), words),
                (times.as_str(), words),
            ];
            let lines = flow(&said, room, |text| overlay.text_width(text_size, text));
            heights.push((lines.len() as f32 * LINE_TALL * s + 16.0 * s).max(ROW * s));
            texts.push(lines);
        }
        // The messages to play again come after the tasks.
        heights.extend(about.messages.iter().map(|_| ROW * s));
        let spans = self.place_rows(&heights, area[3]);
        let at = self.list.at;
        // Where a row is, and how much of it shows.
        let row_at = |index: usize| {
            let [from, to] = spans[index].map(|edge| area[1] + edge - at);
            let shown = [from.max(area[1]), to.min(area[1] + area[3])];
            (shown[1] > shown[0]).then(|| {
                let whole = [area[0], from, row_wide, to - from];
                (whole, [area[0], shown[0], row_wide, shown[1] - shown[0]])
            })
        };

        let before = overlay.set_clip(Some(area));
        for (index, row) in self.rows.iter().enumerate() {
            let Some(([x, y, w, h], visible)) = row_at(index) else {
                continue;
            };
            let part = Part::Row(index);
            if self.selected == Some(index) {
                let glow = self.glow();
                let fill = [ACCENT[0], ACCENT[1], ACCENT[2], 0.08 + 0.14 * glow];
                overlay.round_rect(x, y + s, w, h - 2.0 * s, 4.0 * s, fill);
                overlay.rect(x, y + 5.0 * s, 3.0 * s, h - 10.0 * s, ACCENT);
            } else if hovered == Some(part) {
                overlay.round_rect(x, y + s, w, h - 2.0 * s, 4.0 * s, RAISED);
            }
            let number = [x, y, NUMBER * s, ROW * s];
            middle(overlay, number, 13.0 * s, DIM, &(index + 1).to_string());
            let lines = &texts[index];
            let block = lines.len() as f32 * LINE_TALL * s;
            let first = y + (h - block) / 2.0 + 2.0 * s;
            for (line, pieces) in lines.iter().enumerate() {
                let top = first + line as f32 * LINE_TALL * s;
                for piece in pieces {
                    let left = x + NUMBER * s + piece.left;
                    overlay.text(left, top, text_size, piece.colour, &piece.text);
                }
            }
            let mark = match row.state {
                State::Pending => None,
                State::Success => Some(("Done", GOOD)),
                State::Failed => Some(("Failed", BAD)),
            };
            if let Some((word, colour)) = mark {
                let place = [x + w - MARK * s, y, MARK * s, h];
                middle(overlay, place, 12.0 * s, colour, word);
            }
            parts.push((visible, part));
        }
        let rows = self.rows.len();
        for (index, message) in about.messages.iter().enumerate() {
            let Some(([x, y, w, h], visible)) = row_at(rows + index) else {
                continue;
            };
            let part = Part::Message(index);
            if hovered == Some(part) {
                overlay.round_rect(x, y + s, w, h - 2.0 * s, 4.0 * s, RAISED);
            }
            let message = shortened(overlay, text_size, w - (NUMBER + 4.0) * s, message);
            let top = y + (h - LINE_TALL * s) / 2.0 + 2.0 * s;
            overlay.text(x + NUMBER * s, top, text_size, ACCENT, &message);
            parts.push((visible, part));
        }
        overlay.set_clip(before);

        if self.list.most > 0.0 {
            let bar = [area[0] + area[2] - BAR * s, area[1], BAR * s, area[3]];
            let [x, y, w, h] = bar;
            overlay.round_rect(x + 3.0 * s, y, w - 6.0 * s, h, 2.0 * s, LINE);
            let thumb = super::draw::THUMB * s;
            let top = y + self.list.at / self.list.most * (h - thumb);
            overlay.round_rect(x + s, top, w - 2.0 * s, thumb, 4.0 * s, DIM);
            parts.push((bar, Part::Bar));
        }
    }

    /// The buttons down the right edge, each named.
    fn modern_buttons(&self, overlay: &mut Overlay, width: f32, parts: &mut Vec<(Rect, Part)>) {
        let s = self.scale;
        let hovered = self.part();
        let [wide, tall, apart] = BUTTON.map(|length| length * s);
        for (index, offer) in self.offers.iter().enumerate() {
            let x = width - wide - EDGE * s;
            // Under the frame rate counter.
            let y = 44.0 * s + index as f32 * (tall + apart);
            let part = Part::Offer(index);
            let lit = offer.enabled && hovered == Some(part);
            let fill = if lit { HOVER } else { PANEL };
            overlay.round_rect(x, y, wide, tall, 4.0 * s, fill);
            if offer.enabled {
                overlay.rect(x, y + 4.0 * s, 3.0 * s, tall - 8.0 * s, ACCENT);
            }
            let colour = if offer.enabled { TEXT } else { OFF };
            let word = self.words.get(offer.action.name());
            let word = shortened(overlay, 13.0 * s, wide - 16.0 * s, word);
            middle(overlay, [x, y, wide, tall], 13.0 * s, colour, &word);
            parts.push(([x, y, wide, tall], part));
        }
    }
}

/// Text in the middle of `area`.
fn middle(overlay: &mut Overlay, [x, y, w, h]: Rect, size: f32, colour: Colour, text: &str) {
    let left = (x + (w - overlay.text_width(size, text)) / 2.0).round();
    let top = (y + (h - size * 1.25) / 2.0).round();
    overlay.text(left, top, size, colour, text);
}

/// `text`, ended early with dots if it is wider than `room`.
fn shortened(overlay: &Overlay, size: f32, room: f32, text: &str) -> String {
    if overlay.text_width(size, text) <= room {
        return text.to_owned();
    }
    let mut short = text.to_owned();
    while short.pop().is_some() {
        let dotted = format!("{}…", short.trim_end());
        if overlay.text_width(size, &dotted) <= room {
            return dotted;
        }
    }
    String::new()
}

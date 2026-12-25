//! Draws what is round the map: the task list, the buttons, the zoom bar and what a click does.

use render::Overlay;

use super::art::{Art, Face, Sheet};
use super::layout::{BUTTONS, Button, Layout, Part, Rect};
use super::tasks::{Row, State};
use super::{Live, RouteMap};

/// The black behind the list and texts.
const SHADE: [f32; 4] = [0.0, 0.0, 0.0, 70.0 / 128.0];
const WHITE: [f32; 4] = [1.0; 4];
const BUTTON_TEXT: [f32; 4] = [117.0 / 255.0, 114.0 / 255.0, 109.0 / 255.0, 1.0];
/// Of the place of a task still to do, and of both texts of one that is over.
const PLACE: [f32; 4] = [223.0 / 255.0, 150.0 / 255.0, 89.0 / 255.0, 1.0];
const OVER: [f32; 4] = [1.0, 1.0, 1.0, 60.0 / 128.0];
/// How a name too long for its place goes by: pixels a second, how many pixels it waits first,
/// and how far behind it comes again.
const NAME_SPEED: f64 = 90.0;
const NAME_WAIT: f32 = 120.0;
const NAME_GAP: f32 = 60.0;

/// Parts of the game's pictures: left, top, right and bottom as shares of the picture.
type Uv = [f32; 4];
const BUTTON: [Uv; 2] = [[0.507, 0.001, 0.78, 0.073], [0.507, 0.075, 0.78, 0.146]];
const BACK: Uv = [0.162_11, 0.758_79, 0.201_17, 0.797_85];
const SHOW_TASK: Uv = [0.162_11, 0.798_83, 0.201_17, 0.837_89];
const CENTRE: Uv = [0.122_07, 0.798_83, 0.161_13, 0.837_89];
const SWITCH: Uv = [0.122_07, 0.758_79, 0.161_13, 0.797_85];
const TICK: Uv = [0.006_84, 0.874_02, 0.025_39, 0.892_58];
const CROSS: Uv = [0.034_18, 0.874_02, 0.052_73, 0.892_58];
const LIST_LINE: Uv = [0.072_27, 0.939_45, 0.106_45, 0.951_17];
const LIST_THUMB: Uv = [0.041_99, 0.968_75, 0.067_38, 0.994_14];
const LIST_UP: Uv = [0.037_11, 0.927_73, 0.072_27, 0.962_89];
const LIST_DOWN: Uv = [0.000_98, 0.927_73, 0.036_13, 0.962_89];
const ZOOM_FACE: Uv = [0.0026, 0.0026, 0.264_32, 0.264_32];
const ZOOM_SIDES: [Uv; 2] = [
    [0.409_91, 0.658_94, 0.440_92, 0.717_29],
    [0.373_05, 0.658_94, 0.403_56, 0.717_29],
];
const ZOOM_LINE: Uv = [0.764_97, 0.027_34, 0.789_71, 0.105_47];
const ZOOM_UP: Uv = [0.585_94, 0.015_62, 0.718_75, 0.149_09];
const ZOOM_DOWN: Uv = [0.444_01, 0.014_97, 0.578_78, 0.150_39];
const ZOOM_THUMB: Uv = [0.839_84, 0.031_25, 0.941_41, 0.133_46];

struct Pen<'a> {
    overlay: &'a mut Overlay,
    art: &'a Art,
}

impl Pen<'_> {
    fn sprite(&mut self, sheet: Sheet, uv: Uv, to: Rect, tint: [f32; 4]) {
        if let Some(image) = self.art.sheet(sheet) {
            // All of the game's pictures here are square.
            let side = sheet.side();
            let [l, t, r, b] = uv.map(|share| share * side);
            self.overlay.sprite(image, [l, t, r - l, b - t], to, tint);
        }
    }

    fn shade(&mut self, [x, y, w, h]: Rect) {
        self.overlay.rect(x, y, w, h, SHADE);
    }

    fn width(&mut self, (font, height): Face, text: &str) -> f32 {
        let size = self.overlay.size_for_height(font, height);
        self.overlay.width_in(font, size, text)
    }

    /// A line of text half way down `area`, its left end `across` of the space left over.
    fn text(&mut self, face: Face, area: Rect, across: f32, colour: [f32; 4], text: &str) {
        let (font, height) = face;
        let size = self.overlay.size_for_height(font, height);
        let x = (area[0] + (area[2] - self.width(face, text)) * across).round();
        let y = (area[1] + (area[3] - height) / 2.0).round();
        self.overlay.text_in(font, x, y, size, colour, text);
    }

    /// `text`, ended early with dots if it is wider than `width`.
    fn shortened(&mut self, face: Face, width: f32, text: &str) -> String {
        if self.width(face, text) <= width {
            return text.to_owned();
        }
        let mut short = text.to_owned();
        while short.pop().is_some() {
            let dotted = format!("{}...", short.trim_end());
            if self.width(face, &dotted) <= width {
                return dotted;
            }
        }
        String::new()
    }

    /// Only what falls in `area` is drawn by `draw`.
    fn clipped(&mut self, area: Rect, draw: impl FnOnce(&mut Self)) {
        let before = self.overlay.set_clip(Some(area));
        // Inside what already holds.
        if let Some([x, y, w, h]) = before {
            let (l, t) = (area[0].max(x), area[1].max(y));
            let r = (area[0] + area[2]).min(x + w);
            let b = (area[1] + area[3]).min(y + h);
            self.overlay
                .set_clip(Some([l, t, (r - l).max(0.0), (b - t).max(0.0)]));
        }
        draw(self);
        self.overlay.set_clip(before);
    }

    /// The picture behind the selected row: its corners keep their size.
    fn highlight(&mut self, [x, y, w, h]: Rect, alpha: f32) {
        const EDGE: f32 = 16.0;
        let edge = EDGE.min(w / 2.0).min(h / 2.0);
        let cuts = [0.0, 0.25, 0.75, 1.0];
        let columns = [x, x + edge, x + w - edge, x + w];
        let lines = [y, y + edge, y + h - edge, y + h];
        for (column, across) in columns.windows(2).enumerate() {
            for (line, down) in lines.windows(2).enumerate() {
                let uv = [cuts[column], cuts[line], cuts[column + 1], cuts[line + 1]];
                let to = [across[0], down[0], across[1] - across[0], down[1] - down[0]];
                self.sprite(Sheet::Highlight, uv, to, [1.0, 1.0, 1.0, alpha]);
            }
        }
    }
}

impl RouteMap {
    /// The map and everything round it.
    pub fn draw(&self, overlay: &mut Overlay, live: &Live, size: (u32, u32)) {
        let height = size.1 as f32;
        let row_face = self.art.face(13, height);
        let layout = Layout::new(size, &self.rows, row_face.1);
        let driving = live.train().is_some();
        let on = layout.part_at(self.pointer, &self.scroll, driving);
        let hovered = self.points_at(live, self.pointer).filter(|_| on.is_none());
        self.draw_scene(overlay, live, size, hovered);

        let mut pen = Pen {
            overlay,
            art: &self.art,
        };
        if !self.rows.is_empty() {
            pen.shade(layout.tasks);
            let title = layout.within(layout.tasks, [20.0, 16.0, 301.0, 31.0]);
            pen.shade(title);
            let words = self.words.get("task_list_");
            pen.text(self.art.face(6, height), title, 0.0, WHITE, words);
            pen.clipped(layout.list, |pen| self.draw_rows(pen, &layout, row_face));
            if layout.scrolls() {
                self.draw_list_bar(&mut pen, &layout);
            }
        }

        let face = self.art.face(5, height);
        for button in BUTTONS {
            if button == Button::CentrePlayer && !driving {
                continue;
            }
            let mut area = layout.button(button);
            let part = Some(Part::Button(button));
            if on == part && self.held == part {
                area[0] += 1.0;
                area[1] += 1.0;
            }
            let lit = on == part && (self.held.is_none() || self.held == part);
            pen.sprite(Sheet::Frontend, BUTTON[usize::from(lit)], area, WHITE);
            let (uv, key) = match button {
                Button::Back => (BACK, "back"),
                Button::ShowTask => (SHOW_TASK, "show_task"),
                Button::CentrePlayer => (CENTRE, "centre_player"),
            };
            let icon = layout.within(area, [178.0, 5.0, 36.0, 36.0]);
            pen.sprite(Sheet::Frontend, uv, icon, WHITE);
            let text = layout.within(area, [30.0, 0.0, 150.0, 48.0]);
            pen.text(face, text, 0.5, BUTTON_TEXT, self.words.get(key));
        }
        if hovered.is_some() {
            let area = layout.within(layout.bottom, [804.0, 32.0, 155.0, 36.0]);
            pen.shade(area);
            pen.text(face, area, 1.0, WHITE, self.words.get("switch_jct"));
            let icon = layout.within(area, [155.0, 0.0, 36.0, 36.0]);
            pen.sprite(Sheet::Frontend, SWITCH, icon, WHITE);
        }
        self.draw_zoom(&mut pen, &layout);
    }

    fn draw_rows(&self, pen: &mut Pen, layout: &Layout, face: Face) {
        for (index, row) in self.rows.iter().enumerate() {
            let Some(area) = layout.row(index, &self.scroll) else {
                continue;
            };
            let [_, y, _, h] = area;
            if y + h <= layout.list[1] || y >= layout.list[1] + layout.list[3] {
                continue;
            }
            if self.selected == Some(index) {
                let alpha = if self.list_focused {
                    // Three times in two seconds.
                    let turn = (self.clock * 1.5).fract() * std::f64::consts::TAU;
                    (70.0 + 58.0 * (turn.cos() as f32 + 1.0) / 2.0) / 128.0
                } else {
                    40.0 / 128.0
                };
                pen.highlight(area, alpha);
            }
            self.draw_row(pen, layout, row, area, face);
        }
    }

    fn draw_row(&self, pen: &mut Pen, layout: &Layout, row: &Row, area: Rect, face: Face) {
        let pending = row.state == State::Pending;
        let (text, place) = if pending {
            ([12.0, 4.0, 268.0, 22.0], [17.0, 26.0, 263.0, 22.0])
        } else {
            ([4.0, 4.0, 133.0, 24.0], [137.0, 4.0, 118.0, 24.0])
        };
        let mut text = layout.within(area, text);
        let mut place = layout.within(area, place);
        // The game ends the text with a space and makes its box just wide enough.
        let words = format!("{} ", row.text.trim_end());
        let words = pen.shortened(face, text[2], &words);
        text[2] = pen.width(face, &words).min(text[2]);
        if pending {
            text[3] = face.1;
            place[1] += layout.grown;
            place[3] = face.1;
        } else {
            let end = place[0] + place[2];
            place[0] = text[0] + text[2];
            place[2] = end - place[0];
        }
        let colours = if pending { [WHITE, PLACE] } else { [OVER; 2] };
        pen.text(face, text, 0.0, colours[0], &words);
        if pending {
            self.draw_name(pen, place, face, colours[1], &row.place);
        } else {
            let short = pen.shortened(face, place[2], &row.place);
            pen.text(face, place, 0.0, colours[1], &short);
            let uv = if row.state == State::Success {
                TICK
            } else {
                CROSS
            };
            let mark = layout.within(area, [259.0, 7.0, 19.0, 19.0]);
            pen.sprite(Sheet::Frontend, uv, mark, WHITE);
        }
    }

    /// A name, which goes by from right to left if it is too long for `area`.
    fn draw_name(&self, pen: &mut Pen, area: Rect, face: Face, colour: [f32; 4], name: &str) {
        let width = pen.width(face, name);
        if width <= area[2] {
            pen.text(face, area, 0.0, colour, name);
            return;
        }
        let round = f64::from(width + NAME_GAP + NAME_WAIT);
        let gone = (self.clock * NAME_SPEED).rem_euclid(round) as f32;
        pen.clipped(area, |pen| {
            let mut left = area[0] - (gone - NAME_WAIT).max(0.0);
            while left < area[0] + area[2] {
                pen.text(face, [left, area[1], width, area[3]], 0.0, colour, name);
                left += width + NAME_GAP;
            }
        });
    }

    fn draw_list_bar(&self, pen: &mut Pen, layout: &Layout) {
        let bar = layout.list_bar();
        let line = layout.within(bar, [0.0, 16.0, 32.0, 567.0]);
        pen.sprite(Sheet::Frontend, LIST_LINE, line, WHITE);
        let thumb = layout.within(layout.list_thumb(self.scroll.first), [4.0, 4.0, 24.0, 24.0]);
        pen.sprite(Sheet::Frontend, LIST_THUMB, thumb, WHITE);
        let up = layout.within(bar, [0.0, 0.0, 32.0, 32.0]);
        pen.sprite(Sheet::Frontend, LIST_UP, up, WHITE);
        let down = layout.within(bar, [0.0, 570.0, 32.0, 32.0]);
        pen.sprite(Sheet::Frontend, LIST_DOWN, down, WHITE);
    }

    fn draw_zoom(&self, pen: &mut Pen, layout: &Layout) {
        let face = layout.within(layout.zoom, [68.0, 84.0, 70.0, 70.0]);
        pen.sprite(Sheet::Icons, ZOOM_FACE, face, WHITE);
        for (uv, y) in ZOOM_SIDES.into_iter().zip([174.0, 301.0]) {
            let side = layout.within(layout.zoom, [128.0, y, 30.0, 53.0]);
            pen.sprite(Sheet::Frontend, uv, side, WHITE);
        }
        let bar = layout.zoom_bar();
        let line = layout.within(bar, [13.0, 15.0, 6.0, 149.0]);
        pen.sprite(Sheet::Icons, ZOOM_LINE, line, WHITE);
        let up = layout.within(bar, [0.0, 0.0, 32.0, 32.0]);
        pen.sprite(Sheet::Icons, ZOOM_UP, up, WHITE);
        let down = layout.within(bar, [0.0, 148.0, 32.0, 32.0]);
        pen.sprite(Sheet::Icons, ZOOM_DOWN, down, WHITE);
        let thumb = layout.zoom_thumb(self.zoom_percent() as f32 / 100.0);
        pen.sprite(Sheet::Icons, ZOOM_THUMB, thumb, WHITE);
    }
}

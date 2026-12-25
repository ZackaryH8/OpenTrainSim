//! Where everything round the map is on the screen, from the game's `FullScreenMapOverlay.dlg`: made for a
//! screen of 1024 by 768 and grown to fit, with the task list and the zoom bar at the edges.

use super::tasks::{Row, State};

/// Left, top, width and height.
pub type Rect = [f32; 4];

/// The size the screen was made for.
const MADE_FOR: [f32; 2] = [1024.0, 768.0];
/// The height of a task, still to do and over.
const ROW_HEIGHTS: [f32; 2] = [53.0, 32.0];
/// The part of the list's scroll bar its thumb goes along: from its top, and how far.
const LIST_TRACK: [f32; 2] = [28.0, 545.0];
const LIST_THUMB: f32 = 32.0;
/// The same of the zoom bar.
const ZOOM_TRACK: [f32; 2] = [32.0, 116.0];
const ZOOM_THUMB: f32 = 24.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    Back,
    ShowTask,
    CentrePlayer,
}

/// What of the screen round the map the pointer can be on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Button(Button),
    Row(usize),
    ListUp,
    ListDown,
    ListBar,
    ZoomUp,
    ZoomDown,
    ZoomBar,
    /// Nothing, but not the map either.
    Panel,
}

pub const BUTTONS: [Button; 3] = [Button::Back, Button::ShowTask, Button::CentrePlayer];

/// How far the task list is scrolled.
#[derive(Debug, Default)]
pub struct Scroll {
    /// The first row wanted at the top.
    pub first: usize,
    /// Pixels the rows are up from where they would be unscrolled, on their way there.
    pub offset: f32,
}

impl Scroll {
    pub fn update(&mut self, seconds: f64, layout: &Layout) {
        self.first = self.first.min(layout.last_first());
        let left = layout.tops.get(self.first).copied().unwrap_or(0.0) - self.offset;
        self.offset += left * (seconds as f32 * 32.0).min(1.0) * 0.5;
        if left.abs() < 1.0 {
            self.offset += left / 2.0;
        }
    }
}

pub struct Layout {
    /// Pixels per unit of the dialog.
    pub scale: f32,
    /// The window of the tasks, that of the buttons and that of the zoom bar.
    pub tasks: Rect,
    pub bottom: Rect,
    pub zoom: Rect,
    /// The task list.
    pub list: Rect,
    /// Where each row starts, pixels from the top of the first, and where the last ends.
    pub tops: Vec<f32>,
    /// How many pixels more a row takes than it was made for, for its text.
    pub grown: f32,
}

impl Layout {
    /// `line` is the height of a line in the list, pixels.
    pub fn new((width, height): (u32, u32), rows: &[Row], line: f32) -> Self {
        let (width, height) = (width as f32, height as f32);
        let scale = (width / MADE_FOR[0]).min(height / MADE_FOR[1]);
        let left = (width - MADE_FOR[0] * scale) / 2.0;
        let top = (height - MADE_FOR[1] * scale) / 2.0;
        let grown = line - 22.0 * scale;
        let mut tops = vec![0.0];
        let mut at = 0.0;
        for row in rows {
            at += match row.state {
                State::Pending => ROW_HEIGHTS[0] * scale + grown,
                State::Success | State::Failed => ROW_HEIGHTS[1] * scale,
            };
            tops.push(at);
        }
        let place = |x: f32, y: f32, w: f32, h: f32| [x, y, w * scale, h * scale];
        Self {
            scale,
            tasks: place(0.0, top, 342.0, 668.0),
            bottom: place(left, top + 668.0 * scale, 1024.0, 100.0),
            zoom: place(width - 204.0 * scale, top + 299.0 * scale, 204.0, 369.0),
            list: place(10.0 * scale, top + 56.0 * scale, 325.0, 603.0),
            tops,
            grown,
        }
    }

    /// A rectangle of the dialog, relative to one on the screen.
    pub fn within(&self, parent: Rect, [x, y, w, h]: Rect) -> Rect {
        let s = self.scale;
        [parent[0] + x * s, parent[1] + y * s, w * s, h * s]
    }

    pub fn button(&self, button: Button) -> Rect {
        let x = match button {
            Button::Back => 40.0,
            Button::ShowTask => 300.0,
            Button::CentrePlayer => 560.0,
        };
        self.within(self.bottom, [x, 25.0, 210.0, 48.0])
    }

    fn all_rows(&self) -> f32 {
        self.tops.last().copied().unwrap_or(0.0)
    }

    /// Whether the rows do not all fit.
    pub fn scrolls(&self) -> bool {
        self.all_rows() > self.list[3]
    }

    /// The first row at the top once the end of the list shows.
    pub fn last_first(&self) -> usize {
        let hidden = self.all_rows() - self.list[3];
        if hidden <= 0.0 {
            return 0;
        }
        let rows = self.tops.len() - 1;
        let first = self.tops.iter().position(|&top| top >= hidden);
        first.unwrap_or(rows).min(rows.saturating_sub(1))
    }

    /// Where a row is on the screen.
    pub fn row(&self, row: usize, scroll: &Scroll) -> Option<Rect> {
        let (top, end) = (*self.tops.get(row)?, *self.tops.get(row + 1)?);
        let [x, y, w, _] = self.list;
        let bar = if self.scrolls() {
            32.0 * self.scale
        } else {
            0.0
        };
        Some([x, y + top - scroll.offset, w - bar, end - top])
    }

    pub fn list_bar(&self) -> Rect {
        self.within(self.list, [293.0, 0.0, 32.0, 602.0])
    }

    pub fn zoom_bar(&self) -> Rect {
        self.within(self.zoom, [86.0, 174.0, 32.0, 180.0])
    }

    /// The thumb of the list's bar.
    pub fn list_thumb(&self, first: usize) -> Rect {
        let share = first as f32 / self.last_first().max(1) as f32;
        let y = LIST_TRACK[0] + share * (LIST_TRACK[1] - LIST_THUMB);
        self.within(self.list_bar(), [0.0, y, LIST_THUMB, LIST_THUMB])
    }

    /// The thumb of the zoom bar, `share` of the way down.
    pub fn zoom_thumb(&self, share: f32) -> Rect {
        let y = ZOOM_TRACK[0] + share * (ZOOM_TRACK[1] - ZOOM_THUMB);
        self.within(self.zoom_bar(), [4.0, y, ZOOM_THUMB, ZOOM_THUMB])
    }

    /// How far down a bar a point is as the middle of its thumb, 0 to 1.
    fn share(&self, bar: Rect, [from, long]: [f32; 2], thumb: f32, y: f64) -> f32 {
        let at = (y as f32 - bar[1]) / self.scale - from - thumb / 2.0;
        (at / (long - thumb)).clamp(0.0, 1.0)
    }

    /// The row the list's bar is at with its thumb pulled to this height.
    pub fn first_at(&self, y: f64) -> usize {
        let share = self.share(self.list_bar(), LIST_TRACK, LIST_THUMB, y);
        (share * self.last_first() as f32).round() as usize
    }

    /// The same for the zoom, 0 to 1 in hundredths.
    pub fn zoom_at(&self, y: f64) -> f64 {
        let share = self.share(self.zoom_bar(), ZOOM_TRACK, ZOOM_THUMB, y);
        f64::from((share * 100.0).round()) / 100.0
    }

    /// What is at a point. `None` for the map. `driving` if there is a train to centre on.
    pub fn part_at(&self, at: [f64; 2], scroll: &Scroll, driving: bool) -> Option<Part> {
        let on = |[x, y, w, h]: Rect| {
            let (px, py) = (at[0] as f32, at[1] as f32);
            px >= x && py >= y && px < x + w && py < y + h
        };
        let ends = |bar: Rect, down: f32, parts: [Part; 3]| {
            if on(self.within(bar, [0.0, 0.0, 32.0, 32.0])) {
                parts[0]
            } else if on(self.within(bar, [0.0, down, 32.0, 32.0])) {
                parts[1]
            } else {
                parts[2]
            }
        };
        for button in BUTTONS {
            if on(self.button(button)) && (driving || button != Button::CentrePlayer) {
                return Some(Part::Button(button));
            }
        }
        if self.tops.len() > 1 && on(self.tasks) {
            if self.scrolls() && on(self.list_bar()) {
                let parts = [Part::ListUp, Part::ListDown, Part::ListBar];
                return Some(ends(self.list_bar(), 570.0, parts));
            }
            let row = (0..self.tops.len() - 1).find(|&row| self.row(row, scroll).is_some_and(on));
            return Some(row.filter(|_| on(self.list)).map_or(Part::Panel, Part::Row));
        }
        if on(self.zoom_bar()) {
            let parts = [Part::ZoomUp, Part::ZoomDown, Part::ZoomBar];
            return Some(ends(self.zoom_bar(), 148.0, parts));
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(count: usize) -> Vec<Row> {
        (0..count).map(|_| Row::example(State::Pending)).collect()
    }

    #[test]
    fn panels_keep_to_the_edges_of_a_wide_screen() {
        let layout = Layout::new((1920, 1080), &rows(2), 22.0);
        assert!((layout.scale - 1.40625).abs() < 1e-5);
        assert_eq!(layout.tasks[0], 0.0);
        assert!((layout.zoom[0] + layout.zoom[2] - 1920.0).abs() < 0.01);
        assert!((layout.bottom[0] - 240.0).abs() < 0.01);
        assert!(!layout.scrolls());
        assert_eq!(layout.last_first(), 0);
    }

    #[test]
    fn a_long_list_scrolls_by_rows() {
        let layout = Layout::new((1024, 768), &rows(20), 22.0);
        // 603 pixels hold eleven rows of 53 and a bit.
        assert!(layout.scrolls());
        assert_eq!(layout.last_first(), 9);
        let bar = layout.list_bar();
        assert_eq!(layout.first_at(f64::from(bar[1])), 0);
        assert_eq!(layout.first_at(f64::from(bar[1] + 600.0)), 9);
        let mut scroll = Scroll {
            first: 3,
            offset: 0.0,
        };
        for _ in 0..200 {
            scroll.update(0.02, &layout);
        }
        assert!((scroll.offset - 159.0).abs() < 0.1);
        let at = [
            f64::from(layout.list[0]) + 5.0,
            f64::from(layout.list[1]) + 5.0,
        ];
        assert_eq!(layout.part_at(at, &scroll, true), Some(Part::Row(3)));
    }

    #[test]
    fn the_map_is_what_no_part_covers() {
        let layout = Layout::new((1024, 768), &rows(1), 22.0);
        let part = |x, y, driving| layout.part_at([x, y], &Scroll::default(), driving);
        assert_eq!(part(500.0, 300.0, true), None);
        assert_eq!(part(60.0, 700.0, true), Some(Part::Button(Button::Back)));
        let centre = Part::Button(Button::CentrePlayer);
        assert_eq!(part(600.0, 700.0, true), Some(centre));
        assert_eq!(part(600.0, 700.0, false), None);
        assert_eq!(part(20.0, 640.0, true), Some(Part::Panel));
        // Without tasks there is no window for them.
        let empty = Layout::new((1024, 768), &[], 22.0);
        assert_eq!(empty.part_at([20.0, 640.0], &Scroll::default(), true), None);
    }

    #[test]
    fn the_zoom_bar_goes_by_hundredths() {
        let layout = Layout::new((1024, 768), &[], 22.0);
        for percent in [0.0_f32, 0.25, 0.5, 1.0] {
            let [_, y, _, h] = layout.zoom_thumb(percent);
            let found = layout.zoom_at(f64::from(y + h / 2.0));
            assert!((found - f64::from(percent)).abs() < 1e-6);
        }
    }
}

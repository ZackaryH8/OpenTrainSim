//! The track profile of the game's HUD (`cTrackProfile`; spec: hud.md, "The track profile").

use world::GradientUnit;

use super::page::{Page, WHITE};
use super::{EngineKind, Hud, Mark, MarkerKind, Situation, fraction_at, trace};

/// The side of `trackprofile_icons.tga`, whose parts are given in shares of it.
const SHEET: f32 = 64.0;
/// A part of the sheet: left, top, right and bottom.
type Icon = [f32; 4];
const SIGNAL: Icon = [0.03125, 0.015_625, 0.109_375, 0.15625];
const LIMIT: Icon = [0.75, 0.03125, 0.9375, 0.15625];
const TRACK_END: Icon = [0.1875, 0.234_375, 0.390_625, 0.421_875];
const STATION: Icon = [0.4375, 0.203_125, 0.984_375, 0.515_625];
const WAGON: Icon = [0.296_875, 0.015_625, 0.4375, 0.15625];
const STEAM: Icon = [0.406, 0.531, 0.766, 0.75];
const DIESEL: Icon = [0.406, 0.766, 0.766, 0.984];
const ELECTRIC: Icon = [0.016, 0.766, 0.375, 0.984];

/// The line, and the texts on it.
const PALE: [f32; 4] = [0.95, 0.95, 0.95, 1.0];
/// The posts of signals and limits.
const POST: [f32; 4] = [0.4, 0.4, 0.4, 1.0];
/// The figures of a limit, on yellow.
const INK: [f32; 4] = [0.1, 0.1, 0.1, 1.0];
/// Half the height of the icons of signals, limits and the end of the track, as a share of the display's.
const ICON: f32 = 0.07;

/// How far off something is, as the display says it.
fn figure(metres: f32, metric: bool) -> String {
    let away = metres / if metric { 1000.0 } else { 1609.344 };
    if away <= 10.0 {
        format!("{away:.2}")
    } else {
        format!("{away:.1}")
    }
}

/// A gradient in percent as the display says it, up or down alike.
fn slope(percent: f32, unit: GradientUnit) -> String {
    let percent = percent.abs();
    match unit {
        GradientUnit::Percent => format!("{percent:.1}%"),
        GradientUnit::PerMill => format!("{:.1}", percent * 10.0),
        GradientUnit::OneInX => match (100.0 / percent + 0.5) as u32 {
            ratio if percent > 1e-6 && ratio < 10_000 => format!("1:{ratio}"),
            _ => "0:0".to_owned(),
        },
    }
}

/// Where the vehicles are drawn, from the rear of the train: the middle and the width of each, metres.
/// Engines take up twice the room of others, and all others the same.
fn places(length: f32, engines: &[bool]) -> Vec<(f32, f32)> {
    let share = |&engine: &bool| if engine { 2.0 } else { 1.0 };
    let one = length / engines.iter().map(share).sum::<f32>().max(1.0);
    let mut from = 0.0;
    let place = |engine| {
        let wide = one * share(engine);
        from += wide;
        (from - wide / 2.0, wide)
    };
    engines.iter().map(place).collect()
}

/// Colours the line from one distance to another, and gives where that starts.
type Stretch<'a> = &'a dyn Fn(&mut Page, f32, f32, [f32; 4]) -> [f32; 2];

/// Where figures have been written: left, top, right and bottom.
#[derive(Default)]
struct Figures(Vec<[f32; 4]>);

impl Figures {
    fn is_free(&self, [left, top, right, bottom]: [f32; 4]) -> bool {
        let mut taken = self.0.iter();
        !taken
            .any(|other| left < other[2] && other[0] < right && top < other[3] && other[1] < bottom)
    }

    /// The top for a figure of `size` that should be `at`: there, or else right under the one
    /// nearest to there that leaves it free (`moveTextOffOthers` 0x180A20560).
    fn take(&mut self, [x, y]: [f32; 2], [wide, tall]: [f32; 2]) -> f32 {
        let area = |top: f32| [x, top, x + wide, top + tall];
        let mut top = y;
        if !self.is_free(area(y)) {
            let under = self.0.iter().map(|other| other[3]);
            let free = under.filter(|&top| self.is_free(area(top)));
            top = free
                .min_by(|a, b| (a - y).abs().total_cmp(&(b - y).abs()))
                .unwrap_or(y);
        }
        self.0.push(area(top));
        top
    }

    fn write(&mut self, page: &mut Page, at: [f32; 2], colour: [f32; 4], text: &str) {
        let size = page.label_size(text);
        let top = self.take(at, size);
        page.label([at[0], top], colour, text);
    }
}

impl Hud {
    /// An icon with its middle at `at`, `half` its height and `aspect` times as wide as it is in
    /// the picture. Gives half its width.
    fn icon(&self, page: &mut Page, icon: Icon, at: [f32; 2], half: f32, aspect: f32) -> f32 {
        let [left, top, right, bottom] = icon.map(|share| share * SHEET);
        let wide = half * aspect * (right - left) / (bottom - top);
        let from = [left, top, right - left, bottom - top];
        let to = [at[0] - wide, at[1] - half, wide * 2.0, half * 2.0];
        page.sprite(self.profile, from, to, WHITE);
        wide
    }

    /// The train from its rear at the left edge, and the line ahead, to scale.
    pub(super) fn monitor(&self, page: &mut Page, area: [f32; 4], situation: &Situation) {
        let [x, y, w, h] = area;
        let track = &situation.track;
        // The display shows `reach` metres, the train among them.
        let per_metre = w / track.reach.max(1.0);
        let across = |distance: f32| x + (track.length + distance) * per_metre;
        let fractions = track.profile_fractions();
        let level = |distance: f32| y + h * (1.0 - fraction_at(&fractions, distance));
        let pixel = 1.0 / page.scale;

        for &(_, mark) in &track.marks {
            if let Mark::Marker { kind, middle, .. } = mark
                && kind == MarkerKind::Platform
            {
                // ASSUMPTION(Q159): the marker itself stands in the middle of its stretch.
                let at = [across(middle), level(middle) - h * 0.15 - pixel];
                self.icon(page, STATION, at, h * 0.15, 1.0);
            }
        }
        let line = |page: &mut Page, from: f32, to: f32, colour| {
            let inner = fractions.iter().map(|point| point.0);
            let inner = inner.filter(|&at| at > from && at < to);
            let points: Vec<[f32; 2]> = std::iter::once(from)
                .chain(inner)
                .chain([to])
                .map(|at| [across(at), level(at)])
                .collect();
            trace(&points, 2.0 * pixel, |part| page.rect(part, colour));
        };
        let ahead = track.reach - track.length;
        let end = fractions.last().map_or(ahead, |point| point.0.min(ahead));
        line(page, -track.length, end, PALE);

        let mut figures = Figures::default();
        for &(distance, mark) in &track.posts {
            let at = across(distance).round();
            let (icon, middle, aspect) = match mark {
                Mark::Signal(_) => (SIGNAL, y + h * 0.225, 1.0),
                Mark::Limit(_) => (LIMIT, y + h * 0.075, 1.2),
                Mark::Marker { .. } => continue,
            };
            page.rect([at, y + h * 0.01, pixel, h * 0.84], POST);
            let half = h * ICON;
            let wide = self.icon(page, icon, [at, middle], half, aspect);
            if let Mark::Limit(limit) = mark {
                let left = if limit >= 100 { 0.5 } else { 0.37 };
                let from = [at - wide * 2.0 * left, middle - half * 1.4];
                figures.write(page, from, INK, &limit.to_string());
            }
            let from = [at + wide + 2.0 * pixel, middle - half - 2.0 * pixel];
            if distance >= 0.0 {
                figures.write(page, from, PALE, &figure(distance, situation.metric));
            }
        }
        // The track ends before the display does.
        if end + 30.0 < ahead {
            let half = h * ICON;
            let [left, top, right, bottom] = TRACK_END;
            let wide = half * (right - left) / (bottom - top);
            let at = [across(end) - wide, level(end) - half];
            self.icon(page, TRACK_END, at, half, 1.0);
        }

        let gradient = slope(track.gradient, track.gradient_unit);
        let foot = h / 7.0;
        page.line_in(
            [x, y + h - foot, w / 15.0, foot],
            page.font,
            0.0,
            WHITE,
            &gradient,
        );
        self.markers(
            page,
            area,
            situation,
            &mut figures,
            &|page, from, to, colour| {
                line(page, from, to, colour);
                [across(from), level(from)]
            },
        );
        self.vehicles(page, h, situation, &|from_rear| {
            let distance = from_rear - track.length;
            [across(distance), level(distance), per_metre]
        });
    }

    /// The stretches of markers in their colours, how far off they are, and their names.
    fn markers(
        &self,
        page: &mut Page,
        [_, y, _, h]: [f32; 4],
        situation: &Situation,
        figures: &mut Figures,
        stretch: Stretch,
    ) {
        let track = &situation.track;
        let pixel = 1.0 / page.scale;
        // Names stand clear of the gradient at the left edge.
        let inset = page.line_width(page.font, &slope(track.gradient, track.gradient_unit)) + 2.0;
        let mut names = Vec::new();
        for &(distance, mark) in &track.marks {
            let Mark::Marker {
                name, kind, length, ..
            } = mark
            else {
                continue;
            };
            let ahead = track.reach - track.length;
            if distance >= ahead {
                continue;
            }
            let end = (distance + length).min(ahead);
            let [at, line] = stretch(page, distance, end, kind.colour());
            if distance >= 0.0 {
                let text = figure(distance, situation.metric);
                figures.write(page, [at, line - 11.0 * pixel], PALE, &text);
            }
            let name = track.names.get(name).map_or("", String::as_str);
            names.push((at + inset, name));
        }
        // A name that would run into the next one ends in dots.
        for (index, &(at, name)) in names.iter().enumerate() {
            let room = names.get(index + 1).map_or(f32::MAX, |next| next.0 - at);
            page.label_within([at, y + h * 0.835], room, PALE, name);
        }
    }

    /// The train standing on the line. `place` has where a distance from its rear is, and the scale.
    fn vehicles(
        &self,
        page: &mut Page,
        h: f32,
        situation: &Situation,
        place: &dyn Fn(f32) -> [f32; 3],
    ) {
        let track = &situation.track;
        let mut cars: Vec<_> = track.cars.iter().collect();
        cars.sort_by(|a, b| b.behind.total_cmp(&a.behind));
        let engines: Vec<bool> = cars.iter().map(|car| car.engine || car.driven).collect();
        for (car, (middle, wide)) in cars.iter().zip(places(track.length, &engines)) {
            let [at, line, per_metre] = place(middle);
            let icon = match situation.reading.engine {
                _ if !car.driven => WAGON,
                EngineKind::Steam => STEAM,
                EngineKind::Electric => ELECTRIC,
                EngineKind::Diesel | EngineKind::Geared => DIESEL,
            };
            let half = wide * per_metre / 2.0;
            let tall = if car.engine || car.driven { 0.666 } else { 1.0 } * half;
            // As wide as its share of the train, whatever the picture's shape.
            let [left, top, right, bottom] = icon;
            let aspect = half / tall * (bottom - top) / (right - left);
            let tall = tall.min(h);
            self.icon(page, icon, [at, line - tall], tall, aspect);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn far_things_have_one_decimal() {
        assert_eq!(figure(1609.344 * 0.41, false), "0.41");
        assert_eq!(figure(1609.344 * 12.34, false), "12.3");
        assert_eq!(figure(500.0, true), "0.50");
    }

    #[test]
    fn gradients_are_told_as_the_track_rules_say() {
        assert_eq!(slope(-1.25, GradientUnit::OneInX), "1:80");
        assert_eq!(slope(0.0, GradientUnit::OneInX), "0:0");
        assert_eq!(slope(0.005, GradientUnit::OneInX), "0:0");
        assert_eq!(slope(-1.5, GradientUnit::Percent), "1.5%");
        assert_eq!(slope(1.5, GradientUnit::PerMill), "15.0");
    }

    #[test]
    fn figures_move_down_off_each_other() {
        let mut figures = Figures::default();
        assert_eq!(figures.take([0.0, 10.0], [20.0, 12.0]), 10.0);
        assert_eq!(figures.take([25.0, 10.0], [20.0, 12.0]), 10.0);
        assert_eq!(figures.take([5.0, 11.0], [20.0, 12.0]), 22.0);
        assert_eq!(figures.take([5.0, 11.0], [10.0, 12.0]), 34.0);
    }

    #[test]
    fn an_engine_takes_the_room_of_two_wagons() {
        let places = places(100.0, &[false, false, true]);
        assert_eq!(places, [(12.5, 25.0), (37.5, 25.0), (75.0, 50.0)]);
    }
}

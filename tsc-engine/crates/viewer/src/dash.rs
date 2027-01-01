//! The driver's HUD in the interface's own style: one bar along the bottom and the line ahead
//! above it. The game's own pictures are the other style, in [`crate::hud`].

use render::Overlay;

mod buttons;

pub use buttons::buttons;

use crate::hud::{self, Lever, Mark, MarkerKind, Mode, Situation, control};

type Colour = [f32; 4];

/// The full bar's width in layout units.
const FULL: f32 = 860.0;

/// The left edge of the power and brake levers in layout units.
pub const POWER: f32 = 204.0;
pub const BRAKE: f32 = 260.0;
/// The top and the height of a lever's bar.
pub const LEVER: [f32; 2] = [28.0, 44.0];

const PANEL: Colour = [0.055, 0.063, 0.072, 0.88];
const TRACK: Colour = [0.21, 0.23, 0.25, 1.0];
const TEXT: Colour = [0.93, 0.94, 0.95, 1.0];
const DIM: Colour = [0.57, 0.60, 0.64, 1.0];
const ACCENT: Colour = [0.961, 0.675, 0.118, 1.0];
const BAD: Colour = [0.937, 0.325, 0.314, 1.0];

/// Draws in layout units from a corner.
struct Pen<'a> {
    overlay: &'a mut Overlay,
    scale: f32,
    at: [f32; 2],
}

impl Pen<'_> {
    fn card(&mut self, [x, y, w, h]: [f32; 4], colour: Colour) {
        let s = self.scale;
        let [left, top] = self.at;
        self.overlay.round_rect(
            left + x * s,
            top + y * s,
            w * s,
            h * s,
            (4.0 * s).min(h * s / 2.0),
            colour,
        );
    }

    fn text(&mut self, x: f32, y: f32, size: f32, colour: Colour, text: &str) {
        let s = self.scale;
        let [left, top] = self.at;
        self.overlay
            .text(left + x * s, top + y * s, size * s, colour, text);
    }

    /// How wide `text` is in layout units.
    fn width(&self, size: f32, text: &str) -> f32 {
        self.overlay.text_width(size * self.scale, text) / self.scale
    }

    fn bold(&mut self, x: f32, y: f32, size: f32, colour: Colour, text: &str) {
        let s = self.scale;
        let [left, top] = self.at;
        self.overlay
            .bold(left + x * s, top + y * s, size * s, colour, text);
    }

    /// Bold text with its middle at `x`.
    fn middle(&mut self, x: f32, y: f32, size: f32, colour: Colour, text: &str) {
        let half = self.overlay.bold_width(size * self.scale, text) / self.scale / 2.0;
        self.bold(x - half, y, size, colour, text);
    }
}

/// How far off something is, in the route's units.
pub fn distance(metres: f32, metric: bool) -> String {
    if metric {
        if metres < 1000.0 {
            format!("{:.0} m", (metres / 10.0).round() * 10.0)
        } else {
            format!("{:.1} km", metres / 1000.0)
        }
    } else if metres < 804.672 {
        format!("{:.0} yd", (metres * 1.093_613 / 10.0).round() * 10.0)
    } else {
        format!("{:.1} mi", metres / 1609.344)
    }
}

/// The speed in the route's unit, the unit, and whether it is over the limit.
fn speed(situation: &Situation) -> (f64, &'static str, bool) {
    let (factor, unit) = if situation.metric {
        (3.6, "km/h")
    } else {
        (2.236_936, "mph")
    };
    let speed = situation.reading.speed.abs() * factor;
    let over = situation
        .track
        .limit
        .is_some_and(|limit| speed > f64::from(limit) + 0.5);
    (speed, unit, over)
}

/// The first limit ahead and the first signal ahead, each with its distance.
fn ahead(situation: &Situation) -> (Option<(f32, i32)>, Option<f32>) {
    let marks = &situation.track.marks;
    let limit = marks.iter().find_map(|&(at, mark)| match mark {
        Mark::Limit(limit) => Some((at, limit)),
        Mark::Signal(_) | Mark::Marker { .. } => None,
    });
    let signal = marks
        .iter()
        .find_map(|&(at, mark)| matches!(mark, Mark::Signal(_)).then_some(at));
    (limit, signal)
}

/// Where the full bar is: its left and top edge, and pixels per layout unit.
fn full_bar(size: (u32, u32), scale: f32) -> ([f32; 2], f32) {
    let (width, height) = (size.0 as f32, size.1 as f32);
    let scale = scale.min(width / (FULL + 24.0));
    let left = ((width - FULL * scale) / 2.0).floor();
    ([left, (height - 108.0 * scale).floor()], scale)
}

/// Where the bar is, as [`full_bar`], and how wide in layout units. `None` if it is off.
pub fn bar(size: (u32, u32), scale: f32, mode: Mode) -> Option<([f32; 2], f32, f32)> {
    const MINIMAL: f32 = 510.0;
    match mode {
        Mode::Off => None,
        Mode::Full => {
            let (at, scale) = full_bar(size, scale);
            Some((at, scale, FULL))
        }
        Mode::Minimal => {
            // A narrow window shrinks the bar rather than cutting it off.
            let scale = scale.min(size.0 as f32 / (MINIMAL + 24.0));
            let top = (size.1 as f32 - 108.0 * scale).floor();
            Some(([12.0 * scale, top], scale, MINIMAL))
        }
    }
}

/// The button for a place of the reverser: forwards, neutral, backwards.
pub fn direction(index: u8) -> [f32; 4] {
    [322.0 + f32::from(index) * 30.0, 30.0, 27.0, 30.0]
}

/// The vehicle in front of which a click at `at` on the train of the full bar's track profile
/// uncouples.
pub fn cut_at(size: (u32, u32), scale: f32, situation: &Situation, at: [f32; 2]) -> Option<usize> {
    let ([left, top], scale) = full_bar(size, scale);
    let [x, y] = [(at[0] - left) / scale, (at[1] - top) / scale];
    if !(-70.0..=-4.0).contains(&y) {
        return None;
    }
    let track = &situation.track;
    let across = Profile::of(FULL, track)?;
    joints(track)
        .map(|(cut, behind)| (cut, (across.x(-behind) - x).abs()))
        .filter(|&(_, off)| off < 14.0)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(cut, _)| cut)
}

/// The joints of the train: the vehicle behind each, and metres from the leading end.
fn joints(track: &hud::Track) -> impl Iterator<Item = (usize, f32)> {
    track.cars.windows(2).enumerate().map(|(index, pair)| {
        // The leading end may be the back of the train.
        (index + 1, pair[0].behind.max(pair[1].behind))
    })
}

/// How the track profile lies across the bar, in layout units.
struct Profile {
    per_metre: f32,
    /// Where the leading end of the train is.
    front: f32,
    span: f32,
}

impl Profile {
    const START: f32 = 14.0;

    /// `None` if there is nothing to show.
    fn of(wide: f32, track: &hud::Track) -> Option<Self> {
        if track.reach <= 0.0 {
            return None;
        }
        let span = wide - 2.0 * Self::START;
        // `reach` metres in all, the train among them, as in the game.
        let per_metre = span / track.reach.max(1.0);
        Some(Self {
            per_metre,
            front: Self::START + track.length * per_metre,
            span,
        })
    }

    fn x(&self, distance: f32) -> f32 {
        let x = self.front + distance * self.per_metre;
        x.clamp(Self::START, Self::START + self.span)
    }
}

pub fn draw(
    overlay: &mut Overlay,
    size: (u32, u32),
    scale: f32,
    mode: Mode,
    situation: &Situation,
) {
    let Some((at, scale, wide)) = bar(size, scale, mode) else {
        return;
    };
    let full = mode == Mode::Full;
    let mut pen = Pen { overlay, scale, at };
    pen.card([0.0, 0.0, wide, 96.0], PANEL);

    let (value, unit, over) = speed(situation);
    let colour = if over { BAD } else { TEXT };
    pen.middle(66.0, 8.0, 52.0, colour, &format!("{value:.0}"));
    pen.middle(66.0, 68.0, 14.0, DIM, unit);

    // The limit, ringed in red as on a sign.
    pen.card([132.0, 22.0, 52.0, 52.0], BAD);
    pen.card([136.0, 26.0, 44.0, 44.0], TEXT);
    let limit = situation
        .track
        .limit
        .map_or_else(|| "-".to_owned(), |limit| limit.to_string());
    pen.middle(158.0, 37.0, 21.0, PANEL, &limit);

    let reading = &situation.reading;
    controls(&mut pen, reading);
    let (next_limit, next_signal) = ahead(situation);
    if !full {
        if let Some((at, limit)) = next_limit {
            pen.text(424.0, 26.0, 13.0, DIM, &format!("Limit {limit}"));
            pen.bold(424.0, 46.0, 18.0, TEXT, &distance(at, situation.metric));
        }
        return;
    }

    let mut gauges = vec![
        ("Brake pipe", format!("{:.1} bar", reading.pipe_bar)),
        ("Cylinder", format!("{:.1} bar", reading.cylinder_bar)),
    ];
    if let Some(dial) = reading.dial(control::AMMETER) {
        gauges.push(("Current", format!("{:.0} A", dial.lever.value)));
    }
    if let Some(dial) = reading.dial(control::RPM) {
        gauges.push(("Engine", format!("{:.0} rpm", dial.lever.value)));
    }
    for (index, (name, value)) in gauges.into_iter().enumerate() {
        let y = 11.0 + index as f32 * 20.0;
        pen.text(430.0, y, 13.0, DIM, name);
        pen.bold(512.0, y, 14.0, TEXT, &value);
    }

    let metric = situation.metric;
    let next = [
        (
            next_limit.map_or_else(|| "Next limit".to_owned(), |(_, l)| format!("Limit {l}")),
            next_limit.map(|(at, _)| distance(at, metric)),
        ),
        (
            "Signal".to_owned(),
            next_signal.map(|at| distance(at, metric)),
        ),
        (
            "Gradient".to_owned(),
            Some(gradient(situation.track.gradient)),
        ),
    ];
    for (index, (name, value)) in next.into_iter().enumerate() {
        let y = 17.0 + index as f32 * 23.0;
        pen.text(604.0, y, 13.0, DIM, &name);
        pen.bold(690.0, y - 1.0, 15.0, TEXT, value.as_deref().unwrap_or("-"));
    }

    let clock = situation.clock.rem_euclid(86400.0) as u32;
    let clock = format!(
        "{:02}:{:02}:{:02}",
        clock / 3600,
        clock / 60 % 60,
        clock % 60
    );
    pen.middle(812.0, 40.0, 17.0, TEXT, &clock);

    line_ahead(&mut pen, wide, situation);
    buttons::draw(&mut pen, situation);
}

/// The power and brake levers and the reverser, in both bars.
fn controls(pen: &mut Pen, reading: &hud::Reading) {
    let frames = [[198.0, 50.0], [316.0, 98.0], [254.0, 50.0]];
    for ([left, wide], _) in frames
        .into_iter()
        .zip(reading.pointed_out)
        .filter(|(_, pointed_out)| *pointed_out)
    {
        pen.card([left - 2.0, 4.0, wide + 4.0, 90.0], ACCENT);
        pen.card([left, 6.0, wide, 86.0], PANEL);
    }
    let readout = |index| (reading.label(index), reading.colour(index));
    lever(pen, POWER, "Power", reading.power, readout(0));
    lever(pen, BRAKE, "Brake", reading.brake, readout(2));

    let name = reading.notches[1].as_ref().map(|notch| notch.name.as_str());
    let caption = name.unwrap_or("Reverser");
    let size = hud::fitted(12.0, pen.width(12.0, caption), 94.0);
    if let Some(colour) = reading.colour(1) {
        let wide = pen.width(size, caption);
        pen.card([319.0, 9.0, wide + 6.0, 16.0], colour);
    }
    pen.text(322.0, 10.0, size, DIM, caption);
    let at = if reading.reverser > 0.0 {
        0
    } else if reading.reverser < 0.0 {
        2
    } else {
        1
    };
    for (index, name) in (0u8..).zip(["F", "N", "R"]) {
        let button @ [x, ..] = direction(index);
        let chosen = index == at;
        pen.card(button, if chosen { ACCENT } else { TRACK });
        pen.middle(x + 13.5, 37.0, 15.0, if chosen { PANEL } else { DIM }, name);
    }
}

fn gradient(percent: f32) -> String {
    if percent.abs() < 0.05 {
        "Level".to_owned()
    } else {
        let way = if percent > 0.0 { "up" } else { "down" };
        format!("{:.1}% {way}", percent.abs())
    }
}

/// A lever as an upright bar, filled from zero towards where it stands.
fn lever(
    pen: &mut Pen,
    x: f32,
    name: &str,
    lever: Option<Lever>,
    (label, behind): (String, Option<Colour>),
) {
    pen.text(x, 10.0, 12.0, DIM, name);
    let [top, tall] = LEVER;
    pen.card([x + 8.0, top, 18.0, tall], TRACK);
    let Some(lever) = lever else {
        pen.middle(x + 17.0, 77.0, 13.0, DIM, "-");
        return;
    };
    let range = (lever.max - lever.min).max(f32::EPSILON);
    let place = |value: f32| top + tall * (1.0 - ((value - lever.min) / range).clamp(0.0, 1.0));
    let (zero, now) = (place(0.0), place(lever.value));
    if (zero - now).abs() > 0.5 {
        let colour = if lever.value < 0.0 { BAD } else { ACCENT };
        pen.card([x + 8.0, zero.min(now), 18.0, (zero - now).abs()], colour);
    }
    let size = hud::fitted(13.0, pen.width(13.0, &label), 54.0);
    if let Some(colour) = behind {
        pen.card([x - 11.0, 75.0, 56.0, 17.0], colour);
    }
    pen.middle(x + 17.0, 77.0, size, TEXT, &label);
}

/// The track profile as in the game: the train at the left, its leading end after it,
/// the line ahead to the right, signals and limits above, and the names of markers under the
/// line behind their distance, a marker's stretch drawn in its colour.
fn line_ahead(pen: &mut Pen, wide: f32, situation: &Situation) {
    let track = &situation.track;
    let ahead = track.reach - track.length;
    let Some(across) = Profile::of(wide, track) else {
        return;
    };
    pen.card([0.0, -70.0, wide, 66.0], PANEL);
    let (start, span) = (Profile::START, across.span);
    let (per_metre, front) = (across.per_metre, across.front);
    let x_of = |distance: f32| across.x(distance);
    let fractions = track.profile_fractions();
    let (base, tall) = (-18.0, 12.0);
    let point = |distance: f32, fraction: f32| [x_of(distance), base - fraction * tall];
    let line = |distance: f32| base - hud::fraction_at(&fractions, distance) * tall;
    if fractions.len() < 2 {
        pen.card([start, base - 2.0, span, 1.5], [0.95, 0.95, 0.95, 1.0]);
    } else {
        let all: Vec<[f32; 2]> = fractions
            .iter()
            .filter(|p| p.0 >= -track.length && p.0 <= ahead)
            .map(|&(d, f)| point(d, f))
            .collect();
        hud::trace(&all, 1.5, |r| pen.card(r, [0.95, 0.95, 0.95, 1.0]));
        for &(distance, mark) in &track.marks {
            if let Mark::Marker { kind, length, .. } = mark {
                if distance >= ahead {
                    continue;
                }
                let end = (distance + length.max(10.0)).min(ahead);
                let mut part = vec![point(distance, hud::fraction_at(&fractions, distance))];
                part.extend(
                    fractions
                        .iter()
                        .filter(|p| p.0 > distance && p.0 < end)
                        .map(|&(d, f)| point(d, f)),
                );
                part.push(point(end, hud::fraction_at(&fractions, end)));
                hud::trace(&part, 2.5, |r| pen.card(r, kind.colour()));
            }
        }
    }
    // The train, a block per vehicle sitting on the line.
    for car in &track.cars {
        let left = x_of(-(car.behind + car.length));
        let width = (car.length * per_metre - 1.5).max(2.0);
        let colour = if car.driven {
            [0.8, 0.22, 0.25, 1.0]
        } else {
            [0.52, 0.6, 0.25, 1.0]
        };
        let y = line(-(car.behind + car.length / 2.0)) - 9.0;
        pen.card([left, y, width, 7.0], colour);
    }
    if situation.uncoupling {
        for (_, behind) in joints(track) {
            let y = line(-behind) - 13.0;
            pen.card([x_of(-behind) - 1.5, y, 2.0, 14.0], ACCENT);
        }
        pen.text(start, -68.0, 12.0, ACCENT, "Click where to uncouple");
    }
    pen.card([front - 0.5, -66.0, 1.0, 46.0], [0.85, 0.85, 0.85, 0.7]);
    let mut free = 0.0_f32;
    for &(at, mark) in track.marks.iter().filter(|(at, _)| *at <= ahead) {
        let x = x_of(at);
        match mark {
            Mark::Signal(aspect) => {
                let lamp = match aspect {
                    Some(0) => [0.1, 0.9, 0.2, 1.0],
                    Some(1) => [1.0, 0.8, 0.0, 1.0],
                    Some(2) => [1.0, 0.15, 0.1, 1.0],
                    _ => TEXT,
                };
                pen.card([x - 1.0, -52.0, 2.0, 24.0], DIM);
                pen.card([x - 4.0, -58.0, 8.0, 8.0], lamp);
            }
            Mark::Marker { name, kind, .. } => {
                if x < free {
                    continue;
                }
                let label = track.names.get(name).map_or("", String::as_str);
                // No distance once the front of the train is past its start, as in the game.
                let text = if at < 0.0 {
                    label.to_owned()
                } else {
                    format!("{} {label}", distance(at, situation.metric))
                };
                let mut left = x + 2.0;
                if kind == MarkerKind::Platform {
                    // The station icon of the profile: a roof on two posts.
                    pen.card([left, -16.0, 10.0, 2.0], ACCENT);
                    pen.card([left + 1.0, -14.0, 2.0, 5.0], ACCENT);
                    pen.card([left + 7.0, -14.0, 2.0, 5.0], ACCENT);
                    left += 13.0;
                }
                pen.text(left, -15.0, 11.0, TEXT, &text);
                free = left + pen.width(11.0, &text) + 10.0;
            }
            Mark::Limit(limit) => {
                pen.card([x - 0.5, -40.0, 1.0, 12.0], BAD);
                pen.middle(x, -58.0, 13.0, ACCENT, &limit.to_string());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_distances_in_the_routes_units() {
        assert_eq!(distance(456.0, true), "460 m");
        assert_eq!(distance(1500.0, true), "1.5 km");
        assert_eq!(distance(100.0, false), "110 yd");
        assert_eq!(distance(1609.344, false), "1.0 mi");
    }

    #[test]
    fn a_click_between_vehicles_picks_the_one_behind() {
        let car = |behind| hud::Blob {
            behind,
            length: 100.0,
            driven: false,
            engine: false,
        };
        let mut track = hud::Track {
            cars: vec![car(0.0), car(100.0), car(200.0)],
            length: 300.0,
            reach: 832.0,
            ..hud::Track::default()
        };
        // A window as wide as the bar with its margins has it at 12, one pixel a unit, and
        // these lengths make a pixel a metre: the leading end is at 326.
        let size = (884, 600);
        let pick = |track: &hud::Track, x: f32| {
            let situation = Situation {
                clock: 0.0,
                metric: true,
                reading: hud::Reading::default(),
                track: track.clone(),
                uncoupling: true,
                goal: None,
                brake_says: None,
            };
            cut_at(size, 1.0, &situation, [x, 450.0])
        };
        assert_eq!(pick(&track, 226.0), Some(1));
        assert_eq!(pick(&track, 130.0), Some(2));
        assert_eq!(pick(&track, 176.0), None);
        assert_eq!(pick(&track, 326.0), None);
        // Going backwards the last vehicle leads.
        track.cars.reverse();
        assert_eq!(pick(&track, 226.0), Some(2));
    }

    #[test]
    fn writes_gradients() {
        assert_eq!(gradient(0.01), "Level");
        assert_eq!(gradient(-1.25), "1.2% down");
    }
}

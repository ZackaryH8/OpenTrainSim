//! Draws the map itself, layer over layer (spec: `route-map.md`, "Layers").

use render::Overlay;
use world::{Cargo, End, Guid, MapSprite};

use super::art::{Art, Face};
use super::chart::{Item, ItemKind, Leg};
use super::{Live, MapView, RouteMap};
use crate::signals::OnMap;

/// Metres past the edge of the screen from which names are still drawn.
const NAME_MARGIN: f64 = 2000.0;
/// How far the train's way is shown each way, metres.
const WAY: f32 = 3000.0;
/// Grey of the track, of tunnel ends, and the colour of the train's way.
const TRACK: [f32; 4] = [0.7, 0.7, 0.7, 1.0];
const TUNNEL: [f32; 4] = [0.75, 0.75, 0.75, 1.0];
const AHEAD: [f32; 4] = [0.5, 0.5, 1.0, 1.0];

/// Where the names' and the objective's scales start and stop fading.
const TEXT_FADE: [f32; 2] = [2000.0, 5000.0];
const LABEL_FADE: [f32; 2] = [10_000.0, 25_000.0];

/// Black copies under a shadowed text, pixels from it.
const SHADOW: [[f32; 2]; 7] = [
    [-1.0, -1.0],
    [1.0, -1.0],
    [1.0, 1.0],
    [-1.0, 1.0],
    [1.0, 2.0],
    [2.0, 1.0],
    [2.0, 2.0],
];

fn fade(scale: f32, [from, to]: [f32; 2]) -> f32 {
    1.0 - (scale.clamp(from, to) - from) / (to - from)
}

/// What the drawing of one frame needs all the time.
struct Pen<'a> {
    overlay: &'a mut Overlay,
    art: &'a Art,
    view: &'a MapView,
    scale: f32,
}

impl Pen<'_> {
    /// Metres that lines may be off their curves.
    fn error(&self) -> f32 {
        ((0.5 / self.view.pixels_per_metre()) as f32).max(0.002)
    }

    fn line(&mut self, points: &[[f64; 2]], width: f32, colour: [f32; 4]) {
        let points: Vec<_> = points.iter().map(|&at| self.view.on_screen(at)).collect();
        self.overlay.line(&points, width / 2.0, colour);
    }

    /// Part of a ribbon, if any of it can be seen.
    fn ribbon(&mut self, live: &Live, id: Guid, part: (f32, f32), width: f32, colour: [f32; 4]) {
        if let Some(line) = live.chart.lines.get(&id)
            && self.view.near(line.middle, line.reach)
        {
            let points = line.points(part.0, part.1, self.error());
            self.line(&points, width, colour);
        }
    }

    /// An upright picture.
    fn sprite(&mut self, sprite: &MapSprite, at: [f64; 2], highlighted: bool) {
        self.turned(sprite, at, [0.0, 1.0], None, highlighted);
    }

    /// A picture whose top points along `heading`, `along` pixels long to each side if given.
    fn turned(
        &mut self,
        sprite: &MapSprite,
        at: [f64; 2],
        heading: [f32; 2],
        along: Option<f32>,
        highlighted: bool,
    ) {
        let alpha = sprite.alpha(self.scale);
        if alpha > 0.0
            && let Some(image) = self.art.icon(sprite, highlighted)
        {
            let half = sprite.size.at(self.scale);
            let centre = self.view.on_screen(at).map(f32::floor);
            let tint = [1.0, 1.0, 1.0, alpha];
            let half = [half, along.unwrap_or(half)];
            self.overlay
                .turned_sprite(image, centre, half, heading, tint);
        }
    }

    /// White text that starts at a point of the screen, moved by `offset` pixels.
    fn text(&mut self, face: Face, at: [f32; 2], offset: [f32; 2], alpha: f32, text: &str) {
        if alpha > 0.0 && !text.is_empty() {
            let (font, height) = face;
            let size = self.overlay.size_for_height(font, height);
            let [x, y] = [0, 1].map(|axis| (at[axis] + offset[axis] + 0.5).floor());
            let white = [1.0, 1.0, 1.0, alpha];
            self.overlay.text_in(font, x, y, size, white, text);
        }
    }
}

impl RouteMap {
    /// Everything on the map, on black. `height` is that of the screen, `hovered` the points
    /// under the pointer.
    pub(super) fn draw_scene(
        &self,
        overlay: &mut Overlay,
        live: &Live,
        (width, height): (u32, u32),
        hovered: Option<usize>,
    ) {
        overlay.rect(0.0, 0.0, width as f32, height as f32, [0.0, 0.0, 0.0, 1.0]);
        let scale = self.view.scale();
        let height = height as f32;
        let mut pen = Pen {
            overlay,
            art: &self.art,
            view: &self.view,
            scale,
        };
        let names = self.art.face(0, height);
        let titles = self.art.face(1, height);
        let label = self.art.face(15, height);
        let track = self.look.track.at(scale);

        grid(&mut pen);
        for &id in &live.chart.order {
            pen.ribbon(live, id, (0.0, f32::MAX), track, TRACK);
        }
        for end in &live.chart.tunnels {
            for wing in end {
                if pen.view.near(wing[0], 10.0) {
                    pen.line(wing, 2.0, TUNNEL);
                }
            }
        }
        let (extra, [r, g, b]) = self.look.junction_line;
        for points in &live.chart.points {
            let state = live.graph.state(points.junction).map_or(0, usize::from);
            if pen.view.near(points.at, 100.0) {
                for leg in points.ways.get(state).into_iter().flatten() {
                    set_way(&mut pen, live, *leg, track + extra, [r, g, b, 1.0]);
                }
            }
        }
        for id in live.way(WAY) {
            pen.ribbon(live, id, (0.0, f32::MAX), track, AHEAD);
        }

        let view = &self.view;
        let items = |margin: f64| {
            let seen = move |item: &&Item| view.near(item.at, margin);
            live.chart.items.iter().filter(seen)
        };
        let alpha = fade(scale, TEXT_FADE);
        if alpha > 0.0 {
            for item in items(NAME_MARGIN) {
                if let ItemKind::Marker(_) = item.kind {
                    let (font, tall) = titles;
                    let size = pen.overlay.size_for_height(font, tall);
                    let at = pen.view.on_screen(item.at);
                    let white = [1.0, 1.0, 1.0, alpha];
                    let angle = text_angle(item.heading);
                    pen.overlay
                        .turned_text(font, at, size, angle, white, &item.text);
                }
            }
        }
        for stretch in &live.chart.stretches {
            let part = (stretch.from, stretch.to);
            pen.ribbon(live, stretch.ribbon, part, track, stretch.kind.colour());
        }
        // Enough for a picture half off the screen.
        let margin = 64.0 / pen.view.pixels_per_metre();
        for item in items(margin) {
            let sprite = match item.kind {
                ItemKind::Milepost => &self.look.milepost,
                ItemKind::Whistle => &self.look.whistle,
                _ => continue,
            };
            pen.sprite(sprite, item.at, false);
            let at = pen.view.on_screen(item.at);
            pen.text(names, at, sprite.text_offset, alpha, &item.text);
        }
        for item in items(margin) {
            let ItemKind::Signal(id) = item.kind else {
                continue;
            };
            let shown = live.signals.and_then(|signals| signals.on_map(id));
            if let Some(sprite) = shown.and_then(|shown| self.look.signals.get(picture(&shown))) {
                pen.turned(sprite, item.at, item.heading, None, false);
                let at = pen.view.on_screen(item.at);
                let [x, y] = sprite.text_offset;
                let offset = [x * item.heading[0], y * item.heading[1]];
                pen.text(names, at, offset, alpha, &item.text);
            }
        }
        for points in &live.chart.points {
            if (live.free_roam || points.manual) && pen.view.near(points.at, margin) {
                let hovered = hovered == Some(points.junction);
                pen.sprite(&self.look.junction, points.at, hovered);
            }
        }
        let each = pen.view.pixels_per_metre() as f32;
        for (index, vehicle) in live.vehicles.iter().enumerate() {
            let sprite = if vehicle.engine {
                &self.look.player_train
            } else {
                &self.look.player_carriage
            };
            if !pen.view.near(vehicle.at, f64::from(vehicle.length)) {
                continue;
            }
            let along = vehicle.length * each / 2.0;
            let heading = snapped(vehicle.heading);
            pen.turned(sprite, vehicle.at, heading, Some(along), false);
            if index == live.driver {
                let at = pen.view.on_screen(vehicle.at);
                let alpha = sprite.alpha(scale);
                pen.text(titles, at, sprite.text_offset, alpha, &live.service);
            }
        }
        for vehicle in &live.others {
            let sprite = if vehicle.engine {
                &self.look.other_train
            } else {
                &self.look.other_carriage
            };
            if pen.view.near(vehicle.at, f64::from(vehicle.length)) {
                let along = vehicle.length * each / 2.0;
                let heading = snapped(vehicle.heading);
                pen.turned(sprite, vehicle.at, heading, Some(along), false);
            }
        }
        for item in items(margin) {
            let sprite = match item.kind {
                ItemKind::Transfer(Cargo::Container) => &self.look.container,
                ItemKind::Transfer(Cargo::Bulk) => &self.look.bulk,
                ItemKind::Transfer(Cargo::Coal) => &self.look.coal,
                ItemKind::Transfer(Cargo::Diesel) => &self.look.diesel,
                ItemKind::Transfer(Cargo::Water) => &self.look.water,
                ItemKind::StoppingPoint => &self.look.stopping,
                _ => continue,
            };
            pen.sprite(sprite, item.at, false);
            let at = pen.view.on_screen(item.at);
            pen.text(names, at, sprite.text_offset, alpha, &item.text);
        }
        for item in items(margin) {
            if item.kind == ItemKind::Portal {
                pen.sprite(&self.look.portal, item.at, false);
                let at = pen.view.on_screen(item.at);
                pen.text(names, at, [0.0; 2], alpha, &item.text);
            }
        }
        if let Some((text, at)) = &self.label {
            let alpha = fade(scale, LABEL_FADE);
            let (font, tall) = label;
            let size = pen.overlay.size_for_height(font, tall);
            let [x, y] = pen.view.on_screen(*at).map(|v| (v + 0.5).floor());
            for [dx, dy] in SHADOW {
                let black = [0.0, 0.0, 0.0, alpha / 4.0];
                pen.overlay.text_in(font, x + dx, y + dy, size, black, text);
            }
            pen.text(label, [x, y], [0.0; 2], alpha, text);
        }
    }

    /// The points whose picture is under a point of the screen.
    pub(super) fn points_at(&self, live: &Live, at: [f64; 2]) -> Option<usize> {
        let scale = self.view.scale();
        let sprite = &self.look.junction;
        if sprite.alpha(scale) <= 0.0 || sprite.texture.is_none() {
            return None;
        }
        let half = sprite.size.at(scale);
        let mut points = live.chart.points.iter();
        points
            .find(|points| {
                let centre = self.view.on_screen(points.at).map(f32::floor);
                (live.free_roam || points.manual)
                    && (0..2).all(|axis| (at[axis] as f32 - centre[axis]).abs() <= half)
            })
            .map(|points| points.junction)
    }
}

/// The way points are set: along the leg, and on past plain joins until its length is used up.
fn set_way(pen: &mut Pen, live: &Live, leg: Leg, width: f32, colour: [f32; 4]) {
    let (mut ribbon, mut end, mut left) = (leg.ribbon, leg.end, leg.metres);
    // Track may run in a circle of nothing.
    for _ in 0..32 {
        let Some(length) = live.graph.length(ribbon) else {
            return;
        };
        let part = match end {
            End::Start => (0.0, left.min(length)),
            End::Finish => ((length - left).max(0.0), length),
        };
        pen.ribbon(live, ribbon, part, width, colour);
        left -= length;
        let far = super::other(end);
        if left <= 0.0 || live.graph.branches_at(ribbon, far) {
            return;
        }
        match live.graph.next(ribbon, far) {
            Some(next) => (ribbon, end) = next,
            None => return,
        }
    }
}

/// Lines a power of two of metres apart, every second, fourth and eighth brighter.
fn grid(pen: &mut Pen) {
    let half = pen.view.reach();
    let mut step = 1.0;
    while half / step >= 24.0 {
        step *= 2.0;
    }
    let centre = pen.view.centre();
    let (reach, middle) = (half * 1.1, centre.map(|at| (at / step).round() as i64));
    let count = (reach / step).ceil() as i64;
    for axis in 0..2 {
        for number in middle[axis] - count..=middle[axis] + count {
            let grey = match number {
                n if n % 8 == 0 => 0.75,
                n if n % 4 == 0 => 0.5,
                n if n % 2 == 0 => 0.25,
                _ => 0.15,
            };
            let ends = [-reach, reach].map(|along| {
                let mut at = centre;
                at[axis] = number as f64 * step;
                at[1 - axis] += along;
                at
            });
            pen.line(&ends, 1.0, [grey, grey, grey, 0.2]);
        }
    }
}

/// The turn of a name along a heading, radians clockwise, so that it never reads upside down.
fn text_angle([east, north]: [f32; 2]) -> f32 {
    use std::f32::consts::{FRAC_PI_2, PI};
    let angle = -north.atan2(east);
    if angle <= -FRAC_PI_2 {
        angle + PI
    } else if angle > FRAC_PI_2 {
        angle - PI
    } else {
        angle
    }
}

/// A heading as one of the 256 the game turns vehicles to.
fn snapped([east, north]: [f32; 2]) -> [f32; 2] {
    let step = std::f32::consts::TAU / 256.0;
    let angle = (east.atan2(north) / step).round() * step;
    [angle.sin(), angle.cos()]
}

/// Which of the blueprint's signal pictures shows this state.
fn picture(signal: &OnMap) -> usize {
    const FAILED: usize = 3;
    // Clear, one yellow, two yellows, danger.
    let aspect = match signal.pro_state {
        0 => 0,
        1 | 10 => 1,
        2 | 11 => 2,
        3 => 3,
        // No such state given: the basic one.
        _ => {
            return match signal.state {
                0 => 2,
                1 => 1,
                2 => 0,
                _ => FAILED,
            };
        }
    };
    // The numbers of the game's pictures, which skip 4, less one.
    if signal.mode == 0 {
        [7, 5, 6, 4][aspect]
    } else if signal.current_mode == 0 {
        [12, 10, 11, 9][aspect]
    } else if aspect == 3 {
        if signal.current_mode == 2 { 18 } else { 8 }
    } else {
        FAILED
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signals_have_the_picture_of_their_state() {
        let shown = |state, pro_state, mode, current_mode| {
            picture(&OnMap {
                state,
                pro_state,
                mode,
                current_mode,
            })
        };
        // Without a pro state: red, amber, green, and failed before any is given.
        assert_eq!(
            [2, 1, 0, -1].map(|state| shown(state, -1, 0, 0)),
            [0, 1, 2, 3]
        );
        assert_eq!([0, 1, 2, 3].map(|pro| shown(0, pro, 0, 0)), [7, 5, 6, 4]);
        assert_eq!(
            [0, 10, 11, 3].map(|pro| shown(0, pro, 1, 0)),
            [12, 10, 11, 9]
        );
        assert_eq!((shown(0, 3, 1, 1), shown(0, 3, 1, 2)), (8, 18));
        assert_eq!(shown(0, 0, 1, 1), 3);
    }

    #[test]
    fn names_are_never_upside_down() {
        use std::f32::consts::FRAC_PI_4;
        let near = |a: f32, b: f32| assert!((a - b).abs() < 1e-5, "{a} is not {b}");
        near(text_angle([1.0, 0.0]), 0.0);
        near(text_angle([-1.0, 0.0]), 0.0);
        near(text_angle([1.0, 1.0]), -FRAC_PI_4);
        near(text_angle([-1.0, -1.0]), -FRAC_PI_4);
        near(text_angle([0.0, 1.0]), std::f32::consts::FRAC_PI_2);
    }

    #[test]
    fn text_fades_between_its_scales() {
        assert_eq!(fade(1000.0, TEXT_FADE), 1.0);
        assert_eq!(fade(3500.0, TEXT_FADE), 0.5);
        assert_eq!(fade(9000.0, TEXT_FADE), 0.0);
    }
}

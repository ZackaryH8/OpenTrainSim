//! The sign over the place a task is at, while the task list is open: a disc with a picture of the
//! job on a point that stands on the place, and on it the place's name and how far it is (spec:
//! `task-list.md` rules 18 to 23). It shrinks with the distance, but never so far that its words
//! would not fit on it (DIFFERENCES D06), and it shows through everything. A place out
//! of view gets an arrow at that edge of the picture instead.

use glam::{DVec3, Vec3};
use render::Camera;

use crate::frontend::{Pen, Rect, Sheet, Uv};

/// How wide the sign is at its largest and its smallest, as shares of the picture's width.
const WIDEST: f32 = 0.125;
const NARROWEST: f32 = 0.0125;
/// Metres to the camera within which it is at its widest, and from which it is at its narrowest.
const NEAR: f64 = 100.0;
const FAR: f64 = 10_000.0;
/// How much wider the disc is than the least that holds the words.
const MARGIN: f32 = 1.08;
/// How large the point is at the least, as a share of the disc.
const TAIL: f32 = 0.4;
/// The side of an arrow, as a share of the picture's height.
const ARROW: f32 = 0.05;

/// Parts of `IDO_Marker_Icons1`.
const POINT: Uv = [0.667, 0.667, 0.995, 0.995];
const ARROW_UP: Uv = [0.5, 0.666, 0.662, 0.829];
const ARROW_LEFT: Uv = [0.5, 0.832, 0.662, 0.995];

/// The number of the game's typeface for the words.
const FACE: usize = 15;
const WHITE: [f32; 4] = [1.0; 4];
/// Behind the words, so that they can be read against the sky.
const SHADOW: [f32; 4] = [0.0, 0.0, 0.0, 0.75];

/// What the disc shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Stop,
    Pass,
    Passengers,
    Fuel,
    Freight,
    Couple,
}

impl Icon {
    fn uv(self) -> Uv {
        match self {
            Self::Stop => [0.334, 0.335, 0.663, 0.663],
            Self::Pass => [0.666, 0.334, 0.994, 0.663],
            Self::Passengers => [0.335, 0.003, 0.662, 0.33],
            Self::Fuel => [0.003, 0.003, 0.33, 0.33],
            Self::Freight => [0.665, 0.003, 0.993, 0.33],
            Self::Couple => [0.002, 0.334, 0.33, 0.663],
        }
    }
}

/// The place a sign stands on, and what it says.
#[derive(Debug, Clone, PartialEq)]
pub struct TargetSign {
    pub at: DVec3,
    pub icon: Icon,
    pub name: String,
    /// How far the train has to go to it.
    pub metres: f32,
    pub metric: bool,
}

/// What is drawn for a place.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Shape {
    Sign { disc: Rect, point: Rect },
    Arrow { uv: Uv, to: Rect },
}

/// How wide the sign is, as a share of the picture's width, `squared` metres² from the camera.
fn share(squared: f64) -> f32 {
    let near = (FAR * FAR - squared) / (FAR * FAR - NEAR * NEAR);
    NARROWEST + (WIDEST - NARROWEST) * near.clamp(0.0, 1.0) as f32
}

/// The words as they are written, one below the other, and how wide a disc has to be to hold them,
/// pixels. The name is broken in two where that makes the disc smaller. `width` measures a text
/// and `line` is the height of one.
fn lay_out(name: &str, far: &str, line: f32, width: impl Fn(&str) -> f32) -> (Vec<String>, f32) {
    let across = |rows: &[String]| {
        let middle = rows.len() as f32 / 2.0;
        let corners = rows.iter().enumerate().map(|(row, text)| {
            let top = row as f32 - middle;
            let high = top.abs().max((top + 1.0).abs()) * line;
            high.hypot(width(text) / 2.0)
        });
        2.0 * MARGIN * corners.fold(0.0, f32::max)
    };
    let whole = vec![name.to_owned(), far.to_owned()];
    let broken = name.match_indices(' ').map(|(at, _)| {
        let (first, second) = (name[..at].trim(), name[at..].trim());
        vec![first.to_owned(), second.to_owned(), far.to_owned()]
    });
    let ways = std::iter::once(whole).chain(broken).map(|rows| {
        let across = across(&rows);
        (rows, across)
    });
    ways.min_by(|a, b| a.1.total_cmp(&b.1)).unwrap_or_default()
}

/// The shape for a place `seen` as [`Camera::project`] has it, in a picture of `size`. The disc is
/// at least `least` pixels wide.
fn shape(seen: Vec3, squared: f64, icon: Icon, size: (u32, u32), least: f32) -> Shape {
    let (width, height) = (size.0 as f32, size.1 as f32);
    let x = (seen.x + 1.0) / 2.0 * width;
    let y = (1.0 - seen.y) / 2.0 * height;
    let own = share(squared) * width;
    let wide = own.max(least);
    // Its own size, or a small one below a disc made larger.
    let tail = own.max(wide * TAIL);
    let tall = |wide, [left, top, right, bottom]: Uv| wide * (bottom - top) / (right - left);
    let (point, disc) = (tall(tail, POINT), tall(wide, icon.uv()));
    let left = x - wide / 2.0;
    let top = y - point - disc;
    let behind = seen.z <= 0.0;
    if !behind && left + wide > 0.0 && left < width && y > 0.0 && top < height {
        return Shape::Sign {
            disc: [left, top, wide, disc],
            point: [x - tail / 2.0, y - point, tail, point],
        };
    }
    let side = ARROW * height;
    // Mirrored for the right and the bottom edge.
    let [l, t, r, b] = ARROW_LEFT;
    let left_edge = |edge: f32, uv| Shape::Arrow {
        uv,
        to: [edge, y.clamp(side, height) - side, side, side],
    };
    let to_left = left_edge(0.0, ARROW_LEFT);
    let to_right = left_edge(width - side, [r, t, l, b]);
    if behind {
        // What is behind the camera comes out mirrored.
        return if x < width / 2.0 { to_right } else { to_left };
    }
    if left + wide <= 0.0 {
        return to_left;
    }
    if left >= width {
        return to_right;
    }
    let [l, t, r, b] = ARROW_UP;
    let across = x.clamp(0.0, width - side);
    if y <= 0.0 {
        Shape::Arrow {
            uv: ARROW_UP,
            to: [across, 0.0, side, side],
        }
    } else {
        Shape::Arrow {
            uv: [l, b, r, t],
            to: [across, height - side, side, side],
        }
    }
}

/// How far it is in the game's words. `unit` gives its word for `metres`, `km`, `feet` or `miles`.
fn distance<'a>(metres: f32, metric: bool, unit: impl Fn(&'static str) -> &'a str) -> String {
    const MILE: f32 = 1609.344;
    let miles = metres / MILE;
    if metric && metres < 100.0 {
        format!("{} {}", (metres + 0.5) as u32, unit("metres"))
    } else if metric {
        format!("{:.2} {}", metres / 1000.0, unit("km"))
    } else if miles < 0.1 {
        format!("{} {}", (miles * 5280.0 + 0.5) as u32, unit("feet"))
    } else {
        format!("{miles:.2} {}", unit("miles"))
    }
}

impl TargetSign {
    /// Draws it as `camera` sees its place in a picture of `size`, with words `scale` times the
    /// game's own size.
    pub fn draw<'a>(
        &self,
        pen: &mut Pen,
        camera: &Camera,
        size: (u32, u32),
        scale: f32,
        unit: impl Fn(&'static str) -> &'a str,
    ) {
        let seen = camera.project(self.at, size.0 as f32 / size.1 as f32);
        let squared = self.at.distance_squared(camera.position);
        let face = pen.front.face(FACE, scale);
        let line = face.1;
        let far = distance(self.metres, self.metric, unit);
        let (rows, least) = lay_out(&self.name, &far, line, |text| pen.width(face, text));
        let (disc, point) = match shape(seen, squared, self.icon, size, least) {
            Shape::Sign { disc, point } => (disc, point),
            Shape::Arrow { uv, to } => return pen.sprite(Sheet::Targets, uv, to, WHITE),
        };
        pen.sprite(Sheet::Targets, self.icon.uv(), disc, WHITE);
        pen.sprite(Sheet::Targets, POINT, point, WHITE);
        // ASSUMPTION(Q145): the lines stand around the middle of the disc, on a shadow.
        let top = disc[1] + (disc[3] - line * rows.len() as f32) / 2.0;
        for (row, text) in rows.iter().enumerate() {
            let area = [disc[0], top + line * row as f32, disc[2], line];
            let off = scale.max(1.0);
            let below = [area[0] + off, area[1] + off, area[2], area[3]];
            pen.text(face, below, 0.5, SHADOW, text);
            pen.text(face, area, 0.5, WHITE, text);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: (u32, u32) = (2000, 1000);

    fn at(x: f32, y: f32, z: f32) -> Shape {
        shape(Vec3::new(x, y, z), 1e10, Icon::Stop, SIZE, 0.0)
    }

    #[test]
    fn it_shrinks_down_to_a_tenth() {
        assert_eq!(share(50.0 * 50.0), 0.125);
        assert_eq!(share(100.0 * 100.0), 0.125);
        assert!((share(5e7) - 0.06875).abs() < 1e-4);
        assert_eq!(share(1e8), 0.0125);
        assert_eq!(share(50_000.0 * 50_000.0), 0.0125);
    }

    #[test]
    fn its_point_stands_on_the_place() {
        let Shape::Sign { disc, point } = at(0.0, 0.0, 50_000.0) else {
            panic!("the place is in view");
        };
        assert_eq!(point[0] + point[2] / 2.0, 1000.0);
        assert!((point[1] + point[3] - 500.0).abs() < 1e-3);
        assert!((disc[1] + disc[3] - point[1]).abs() < 1e-3);
        assert_eq!((disc[2], point[2]), (25.0, 25.0));
    }

    #[test]
    fn a_far_sign_is_as_large_as_its_words() {
        let sized = |squared| {
            let seen = Vec3::new(0.0, 0.0, 1.0);
            match shape(seen, squared, Icon::Stop, SIZE, 150.0) {
                Shape::Sign { disc, point } => (disc, point),
                Shape::Arrow { .. } => panic!("the place is in view"),
            }
        };
        let (disc, point) = sized(2.5e9);
        assert_eq!((disc[2], point[2]), (150.0, 60.0));
        assert_eq!(point[0] + point[2] / 2.0, 1000.0);
        assert!((point[1] + point[3] - 500.0).abs() < 1e-3);
        assert!((disc[1] + disc[3] - point[1]).abs() < 1e-3);
        // Near by it is larger than that anyway.
        let (disc, point) = sized(100.0);
        assert_eq!((disc[2], point[2]), (250.0, 250.0));
    }

    #[test]
    fn the_words_fit_on_the_disc() {
        let width = |text: &str| 10.0 * text.len() as f32;
        let (rows, across) = lay_out("GOAL", "35.65 km", 24.0, width);
        assert_eq!(rows, ["GOAL", "35.65 km"]);
        assert!((across - 2.0 * MARGIN * 24.0_f32.hypot(40.0)).abs() < 1e-3);
        // Broken where the disc gets smallest.
        let (rows, across) = lay_out("Harbour Platform2", "62.14 km", 24.0, width);
        assert_eq!(rows, ["Harbour", "Platform2", "62.14 km"]);
        assert!((across - 2.0 * MARGIN * 36.0_f32.hypot(40.0)).abs() < 1e-3);
        for (row, text) in rows.iter().enumerate() {
            let top = 24.0 * (row as f32 - 1.5);
            for y in [top, top + 24.0] {
                assert!(y.hypot(width(text) / 2.0) < across / 2.0);
            }
        }
    }

    #[test]
    fn a_place_out_of_view_has_an_arrow_at_its_edge() {
        let place = |shape| match shape {
            Shape::Arrow { uv, to } => (uv[0] > uv[2], uv[1] > uv[3], to),
            Shape::Sign { .. } => panic!("the place is out of view"),
        };
        let side = 50.0;
        let middle = 450.0;
        assert_eq!(
            place(at(-2.0, 0.0, 1.0)),
            (false, false, [0.0, middle, side, side])
        );
        assert_eq!(
            place(at(2.0, 0.0, 1.0)),
            (true, false, [1950.0, middle, side, side])
        );
        assert_eq!(
            place(at(0.0, 2.0, 1.0)),
            (false, false, [1000.0, 0.0, side, side])
        );
        assert_eq!(
            place(at(0.0, -2.0, 1.0)),
            (false, true, [1000.0, 950.0, side, side])
        );
        // Behind the camera and mirrored: what comes out left is to the right.
        assert_eq!(place(at(-0.5, 0.0, -1.0)).2[0], 1950.0);
        assert_eq!(place(at(0.5, 0.0, -1.0)).2[0], 0.0);
        // Never past a corner.
        assert_eq!(place(at(-2.0, 9.0, 1.0)).2, [0.0, 0.0, side, side]);
        assert_eq!(place(at(-2.0, -9.0, 1.0)).2, [0.0, 950.0, side, side]);
    }

    #[test]
    fn distances_change_unit_as_in_the_game() {
        let far = |metres, metric| distance(metres, metric, |unit| unit);
        assert_eq!(far(99.4, true), "99 metres");
        assert_eq!(far(100.0, true), "0.10 km");
        assert_eq!(far(52_345.0, true), "52.35 km");
        assert_eq!(far(100.0, false), "328 feet");
        assert_eq!(far(1609.344, false), "1.00 miles");
    }
}

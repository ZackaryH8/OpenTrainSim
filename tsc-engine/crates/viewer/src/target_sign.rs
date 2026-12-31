//! The sign over the place a task is at, while the task list is open: a disc with a picture of the
//! job on a point that stands on the place, and on it the place's name and how far it is (spec:
//! `task-list.md` rules 18 to 23). It shrinks with the distance but its words do not, and it shows
//! through everything. A place out of view gets an arrow at that edge of the picture instead. [`modern`] has it in our own
//! style.

mod modern;

use glam::{DVec3, Vec3};
use render::Camera;

use crate::frontend::{Pen, Rect, Sheet, Uv};

/// How wide the sign is at its largest and its smallest, as shares of the picture's width.
const WIDEST: f32 = 0.125;
const NARROWEST: f32 = 0.0125;
/// Metres to the camera within which it is at its widest, and from which it is at its narrowest.
const NEAR: f64 = 100.0;
const FAR: f64 = 10_000.0;
/// The side of an arrow, as a share of the picture's height.
const ARROW: f32 = 0.05;

/// Parts of `IDO_Marker_Icons1`.
const POINT: Uv = [0.667, 0.667, 0.995, 0.995];
const ARROW_UP: Uv = [0.5, 0.666, 0.662, 0.829];
const ARROW_LEFT: Uv = [0.5, 0.832, 0.662, 0.995];

/// The number of the game's typeface for the words.
const FACE: usize = 15;
const WHITE: [f32; 4] = [1.0; 4];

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

/// The shape for a place `seen` as [`Camera::project`] has it, in a picture of `size`.
fn shape(seen: Vec3, squared: f64, icon: Icon, size: (u32, u32)) -> Shape {
    let (width, height) = (size.0 as f32, size.1 as f32);
    let x = (seen.x + 1.0) / 2.0 * width;
    let y = (1.0 - seen.y) / 2.0 * height;
    let wide = share(squared) * width;
    let tall = |[left, top, right, bottom]: Uv| wide * (bottom - top) / (right - left);
    let (point, disc) = (tall(POINT), tall(icon.uv()));
    let left = x - wide / 2.0;
    let top = y - point - disc;
    let behind = seen.z <= 0.0;
    if !behind && left + wide > 0.0 && left < width && y > 0.0 && top < height {
        return Shape::Sign {
            disc: [left, top, wide, disc],
            point: [left, y - point, wide, point],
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
    // As in the game, which keeps it a whole arrow from the left edge but lets it leave on the right.
    let across = x.clamp(side, width);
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
        let (disc, point) = match shape(seen, squared, self.icon, size) {
            Shape::Sign { disc, point } => (disc, point),
            Shape::Arrow { uv, to } => return pen.sprite(Sheet::Targets, uv, to, WHITE),
        };
        pen.sprite(Sheet::Targets, self.icon.uv(), disc, WHITE);
        pen.sprite(Sheet::Targets, POINT, point, WHITE);
        // The first line hangs from the middle of the disc.
        let face = pen.front.face(FACE, scale);
        let line = face.1;
        let middle = disc[1] + disc[3] / 2.0;
        let far = distance(self.metres, self.metric, unit);
        for (row, text) in [&self.name, &far].into_iter().enumerate() {
            let area = [disc[0], middle + line * row as f32, disc[2], line];
            pen.text(face, area, 0.5, WHITE, text);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: (u32, u32) = (2000, 1000);

    fn at(x: f32, y: f32, z: f32) -> Shape {
        shape(Vec3::new(x, y, z), 1e10, Icon::Stop, SIZE)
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
        // Its left edge is at the place, but never nearer to the left than its own width.
        assert_eq!(place(at(-0.99, 2.0, 1.0)).2[0], 50.0);
        assert_eq!(place(at(0.99, 2.0, 1.0)).2[0], 1990.0);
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

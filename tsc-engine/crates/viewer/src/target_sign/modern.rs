//! The sign in the interface's own style: a card like those of the HUD, on a stem that stands on
//! the place. It is always as large, so that it can be read from any distance. A place out of view
//! gets a chevron at that edge of the picture.

use glam::Vec3;
use render::{Camera, Overlay};

use super::{Icon, TargetSign, distance};
use crate::frontend::Rect;
use crate::task_list::modern::{ACCENT, DIM, PANEL, TEXT};

/// The sizes of the job, the name and the distance.
const JOB: f32 = 10.0;
const NAME: f32 = 15.0;
const FAR: f32 = 12.0;
/// How far below the top of the card each of them starts, and how high the card is.
const ROWS: [f32; 3] = [9.0, 22.0, 42.0];
const TALL: f32 = 62.0;
const PAD: f32 = 12.0;
/// Between the card and the place.
const STEM: f32 = 26.0;
/// The dot on the place.
const DOT: f32 = 9.0;
/// Between a card or a chevron and the edge of the picture.
const EDGE: f32 = 12.0;
/// The side of the chevron's plate.
const PLATE: f32 = 34.0;

/// What is drawn for a place.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Shape {
    Card {
        card: Rect,
        tip: [f32; 2],
    },
    /// `towards` is right and down.
    Chevron {
        plate: Rect,
        towards: [f32; 2],
    },
}

/// The shape for a place `seen` as [`Camera::project`] has it. What is left of `clear` pixels is
/// under the task list. A card is `wide` pixels wide, and all else `s` times its own size.
fn shape(seen: Vec3, size: (u32, u32), clear: f32, wide: f32, s: f32) -> Shape {
    let (width, height) = (size.0 as f32, size.1 as f32);
    let x = (seen.x + 1.0) / 2.0 * width;
    let y = (1.0 - seen.y) / 2.0 * height;
    let edge = EDGE * s;
    // A low or narrow window has no room to keep to.
    let within = |at: f32, low: f32, high: f32| at.min(high).max(low);
    let behind = seen.z <= 0.0;
    let towards = if behind {
        // What is behind the camera comes out mirrored.
        [if x < width / 2.0 { 1.0 } else { -1.0 }, 0.0]
    } else if x < clear {
        [-1.0, 0.0]
    } else if x > width {
        [1.0, 0.0]
    } else if y < 0.0 {
        [0.0, -1.0]
    } else if y > height {
        [0.0, 1.0]
    } else {
        let tall = TALL * s;
        let left = within(x - wide / 2.0, clear + edge, width - edge - wide);
        let top = (y - STEM * s - tall).max(edge);
        return Shape::Card {
            card: [left, top, wide, tall],
            tip: [x, y],
        };
    };
    let side = PLATE * s;
    let across = [clear + edge, width - edge - side];
    let down = [edge, height - edge - side];
    let along = |towards: f32, at: f32, [low, high]: [f32; 2]| match towards {
        -1.0 => low,
        1.0 => high,
        _ => within(at - side / 2.0, low, high),
    };
    // The height of a place behind the camera says nothing.
    let y = if behind { height / 2.0 } else { y };
    let plate = [
        along(towards[0], x, across),
        along(towards[1], y, down),
        side,
        side,
    ];
    Shape::Chevron { plate, towards }
}

impl Icon {
    fn word(self) -> &'static str {
        match self {
            Self::Stop => "STOP",
            Self::Pass => "PASS",
            Self::Passengers => "PASSENGERS",
            Self::Fuel => "FUEL",
            Self::Freight => "FREIGHT",
            Self::Couple => "COUPLING",
        }
    }
}

impl TargetSign {
    /// Draws it as `camera` sees its place in a picture of `size`, `s` times its own size and
    /// right of `clear` pixels.
    pub fn draw_modern<'a>(
        &self,
        overlay: &mut Overlay,
        camera: &Camera,
        size: (u32, u32),
        clear: f32,
        s: f32,
        unit: impl Fn(&'static str) -> &'a str,
    ) {
        let far = distance(self.metres, self.metric, unit);
        let job = self.icon.word();
        let words = overlay
            .bold_width(NAME * s, &self.name)
            .max(overlay.text_width(FAR * s, &far))
            .max(overlay.bold_width(JOB * s, job));
        let wide = (words + 2.0 * PAD * s).ceil();
        let seen = camera.project(self.at, size.0 as f32 / size.1 as f32);
        match shape(seen, size, clear, wide, s) {
            Shape::Card {
                card: [x, y, w, h],
                tip,
            } => {
                let foot = y + h;
                if tip[1] > foot {
                    // It leans if the card is held back at an edge.
                    let top = [tip[0].clamp(x + PAD * s, x + w - PAD * s), foot];
                    overlay.line(&[top, tip], s.max(1.0), ACCENT);
                }
                let dot = DOT * s;
                let corner = tip.map(|at| at - dot / 2.0);
                overlay.round_rect(corner[0], corner[1], dot, dot, dot / 2.0, ACCENT);
                overlay.round_rect(x, y, w, h, 4.0 * s, PANEL);
                overlay.rect(x, y + 4.0 * s, 3.0 * s, h - 8.0 * s, ACCENT);
                let left = x + PAD * s;
                let [first, second, third] = ROWS.map(|row| y + row * s);
                overlay.bold(left, first, JOB * s, ACCENT, job);
                overlay.bold(left, second, NAME * s, TEXT, &self.name);
                overlay.text(left, third, FAR * s, DIM, &far);
            }
            Shape::Chevron {
                plate: [x, y, w, h],
                towards: [right, down],
            } => {
                overlay.round_rect(x, y, w, h, 4.0 * s, PANEL);
                let middle = [x + w / 2.0, y + h / 2.0];
                let reach = w / 5.0;
                // Its point, and its two ends to each side.
                let at = |ahead: f32, beside: f32| {
                    [
                        middle[0] + reach * (right * ahead / 2.0 - down * beside),
                        middle[1] + reach * (down * ahead / 2.0 + right * beside),
                    ]
                };
                let points = [at(-1.0, -1.0), at(1.0, 0.0), at(-1.0, 1.0)];
                overlay.line(&points, 1.5 * s, ACCENT);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: (u32, u32) = (2000, 1000);

    fn at(x: f32, y: f32, z: f32) -> Shape {
        shape(Vec3::new(x, y, z), SIZE, 300.0, 100.0, 1.0)
    }

    #[test]
    fn the_card_stands_over_the_place() {
        let card = [950.0, 500.0 - STEM - TALL, 100.0, TALL];
        let tip = [1000.0, 500.0];
        assert_eq!(at(0.0, 0.0, 9.0), Shape::Card { card, tip });
    }

    #[test]
    fn the_card_stays_in_the_picture() {
        for (x, y, left, top) in [(-0.69, 0.0, 312.0, 412.0), (0.99, 0.99, 1888.0, 12.0)] {
            let Shape::Card { card, .. } = at(x, y, 9.0) else {
                panic!("the place is in view");
            };
            assert_eq!([card[0], card[1]], [left, top]);
        }
    }

    #[test]
    fn a_place_out_of_view_has_a_chevron_at_its_edge() {
        let places = [
            // Under the task list.
            ([-0.9, 0.0, 9.0], [-1.0, 0.0], [312.0, 483.0]),
            ([3.0, 0.0, 9.0], [1.0, 0.0], [1954.0, 483.0]),
            ([0.0, 3.0, 9.0], [0.0, -1.0], [983.0, 12.0]),
            ([0.0, -3.0, 9.0], [0.0, 1.0], [983.0, 954.0]),
            // Behind the camera and mirrored.
            ([-0.5, 5.0, -9.0], [1.0, 0.0], [1954.0, 483.0]),
            ([0.5, 5.0, -9.0], [-1.0, 0.0], [312.0, 483.0]),
        ];
        for ([x, y, z], wanted, corner) in places {
            let Shape::Chevron { plate, towards } = at(x, y, z) else {
                panic!("the place is out of view");
            };
            assert_eq!(towards, wanted);
            assert_eq!([plate[0], plate[1]], corner);
        }
    }
}

//! Drawing a part of the game's HUD layouts.

use render::Image;

use super::face::Face;
use super::layout::{Part, Zone};
use super::page::{POINTED_OUT, Page, WARNING, WHITE};
use super::{Hud, WIDTH};
use crate::dlg::{Kind, Sprite};

/// Style bits of a button's picture: for the button as it is, and down.
const UP: u32 = 1;
const DOWN: u32 = 4;
/// Style bits of a part: its text is a tooltip, or stands to the left or right.
const TOOLTIP: u32 = 0x80;
const LEFT: u32 = 0x100;
const RIGHT: u32 = 0x200;

/// A picture and its width and height in pixels.
#[derive(Debug, Clone, Copy)]
pub(super) struct Picture {
    pub image: Image,
    pub size: [f32; 2],
}

/// Whether the picture numbered `index` of a part shows.
fn shows(kind: Kind, index: usize, count: usize, style: u32, face: &Face) -> bool {
    match kind {
        Kind::Button => style & if face.on { DOWN } else { UP } != 0,
        Kind::States => index == face.state.min(count - 1),
        _ => true,
    }
}

/// The part of `area` and of the picture's rectangle `uv` that is there when `share` is full: from
/// the foot up, or from the left where it is wider than tall.
fn filled(
    [x, y, wide, tall]: [f32; 4],
    [left, top, right, bottom]: [f32; 4],
    share: f32,
) -> ([f32; 4], [f32; 4]) {
    if wide > tall {
        let to = left + (right - left) * share;
        return ([x, y, wide * share, tall], [left, top, to, bottom]);
    }
    let from = bottom - (bottom - top) * share;
    let high = tall * share;
    (
        [x, y + tall - high, wide, high],
        [left, from, right, bottom],
    )
}

impl Hud {
    /// The picture of that name, once it has been loaded.
    pub(super) fn picture(&self, sprite: &Sprite) -> Option<Picture> {
        let name = sprite.texture.to_ascii_lowercase();
        self.pictures.get(&name).copied().flatten()
    }

    pub(super) fn part(&self, page: &mut Page, part: &Part, face: &Face) {
        let [left, top, ..] = part.area;
        let widget = part.widget;
        let tint = if face.pointed_out { POINTED_OUT } else { WHITE };
        for (index, sprite) in widget.sprites.iter().enumerate() {
            let count = widget.sprites.len();
            if !shows(widget.kind, index, count, sprite.style, face) {
                continue;
            }
            let Some(picture) = self.picture(sprite) else {
                continue;
            };
            let [x, y, mut w, h] = sprite.area;
            let mut x = left + x;
            // The band behind it all goes right across the window.
            let band = part.zone == Zone::Frame && w > WIDTH;
            if band {
                x = -page.left / page.scale;
                w = WIDTH - 2.0 * x;
            }
            let mut to = [x, top + y, w, h];
            let mut uv = sprite.uv;
            if band {
                // Its picture is the same all along, but for a clear margin at the left that the
                // game has off the screen.
                uv[0] = (uv[0] + uv[2]) / 2.0;
            }
            if face.fills && index == 0 {
                (to, uv) = filled(to, uv, face.share);
            }
            let [across, down] = picture.size;
            let from = [
                uv[0] * across,
                uv[1] * down,
                (uv[2] - uv[0]) * across,
                (uv[3] - uv[1]) * down,
            ];
            page.sprite(Some(picture.image), from, to, tint);
        }
        if let Some(colour) = face.back {
            page.rect(part.area, colour);
        }
        let Some(text) = face.text.as_deref().filter(|text| !text.is_empty()) else {
            return;
        };
        if widget.style & TOOLTIP != 0 {
            return;
        }
        let across = match widget.style {
            style if style & LEFT != 0 => 0.0,
            style if style & RIGHT != 0 => 1.0,
            _ => 0.5,
        };
        let colour = if face.warns { WARNING } else { WHITE };
        page.line_in(part.area, part.font, across, colour, text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_button_has_a_picture_for_up_and_one_for_down() {
        let of = |on| Face {
            on,
            ..Face::default()
        };
        // The styles of a switch's pictures, and of those of the brakes to choose from.
        for [up, down] in [[0x3b, 0x04], [0x03, 0x0c]] {
            assert!(shows(Kind::Button, 0, 2, up, &of(false)));
            assert!(!shows(Kind::Button, 1, 2, down, &of(false)));
            assert!(!shows(Kind::Button, 0, 2, up, &of(true)));
            assert!(shows(Kind::Button, 1, 2, down, &of(true)));
        }
    }

    #[test]
    fn a_button_with_several_pictures_shows_one() {
        let of = |state| Face {
            state,
            ..Face::default()
        };
        let shown = |state| (0..3).filter(move |&at| shows(Kind::States, at, 3, 0x3f, &of(state)));
        assert!(shown(1).eq([1]));
        assert!(shown(7).eq([2]));
    }

    #[test]
    fn gauges_fill_upwards_and_bars_to_the_right() {
        assert_eq!(
            filled([10.0, 20.0, 8.0, 40.0], [0.0, 0.0, 1.0, 1.0], 0.25),
            ([10.0, 50.0, 8.0, 10.0], [0.0, 0.75, 1.0, 1.0])
        );
        assert_eq!(
            filled([0.0, 0.0, 118.0, 12.0], [0.0, 0.0, 1.0, 0.5], 0.5),
            ([0.0, 0.0, 59.0, 12.0], [0.0, 0.0, 0.5, 0.5])
        );
    }
}

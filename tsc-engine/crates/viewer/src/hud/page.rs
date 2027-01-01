//! Drawing in the HUD's units, and the pictures it is drawn with.

use render::{Font, Image, Overlay};

use crate::frontend::{Frontend, Pen};
use crate::loader::Result;

use super::fitted;

pub const WHITE: [f32; 4] = [1.0, 1.0, 1.0, 1.0];
/// Behind a lever that a tutorial points out.
pub const POINTED_OUT: [f32; 4] = [1.0, 0.7, 0.2, 1.0];
pub const WARNING: [f32; 4] = [1.0, 0.3, 0.25, 1.0];

/// Draws in the HUD's units: 1024 across, from the top of the bar.
pub(super) struct Page<'a> {
    pub overlay: &'a mut Overlay,
    pub scale: f32,
    pub top: f32,
    pub left: f32,
    pub fonts: &'a Frontend,
    /// The typeface of texts that do not name one.
    pub font: u32,
}

impl Page<'_> {
    pub fn place(&self, [x, y, w, h]: [f32; 4]) -> [f32; 4] {
        let s = self.scale;
        [self.left + x * s, self.top + y * s, w * s, h * s]
    }

    pub fn rect(&mut self, area: [f32; 4], colour: [f32; 4]) {
        let [x, y, w, h] = self.place(area);
        self.overlay.rect(x, y, w, h, colour);
    }

    pub fn sprite(&mut self, image: Option<Image>, from: [f32; 4], to: [f32; 4], tint: [f32; 4]) {
        let to = self.place(to);
        match image {
            Some(image) => self.overlay.sprite(image, from, to, tint),
            None => self
                .overlay
                .rect(to[0], to[1], to[2], to[3], [0.2, 0.22, 0.26, 0.6]),
        }
    }

    /// How much larger than their own size texts are. They grow half as fast as the pictures
    /// do (`cFontRenderer::loadFont` 0x180948480).
    fn grown(&self) -> f32 {
        if self.scale > 1.0 {
            1.0 + (self.scale - 1.0) / 2.0
        } else {
            self.scale
        }
    }

    /// The typeface of the track profile and its size: Verdana, 12 pixels from line to line.
    fn label_face(&self) -> (Font, f32) {
        /// From line to line, as a share of the letters' size: nearly the same as Arial's, which
        /// Wine puts in its place.
        const LINE: f32 = 1.2;
        let height = (12.0 * self.grown() + 0.5).floor();
        (self.fonts.verdana(), (height / LINE).floor())
    }

    /// The width and height of a [`label`](Self::label).
    pub fn label_size(&mut self, text: &str) -> [f32; 2] {
        let (font, size) = self.label_face();
        let wide = self.overlay.width_in(font, size, text);
        [wide / self.scale, 12.0 * self.grown() / self.scale]
    }

    /// A text of the track profile from its top left corner.
    pub fn label(&mut self, at: [f32; 2], colour: [f32; 4], text: &str) {
        let [x, y, ..] = self.place([at[0], at[1], 0.0, 0.0]);
        let (font, size) = self.label_face();
        self.overlay.text_in(font, x, y, size, colour, text);
    }

    /// [`label`](Self::label), ended early with dots if it does not fit in `room`.
    pub fn label_within(&mut self, at: [f32; 2], room: f32, colour: [f32; 4], text: &str) {
        let (font, size) = self.label_face();
        let room = room * self.scale;
        if self.overlay.width_in(font, size, text) < room {
            return self.label(at, colour, text);
        }
        let mut short = text.to_owned();
        while short.pop().is_some() {
            let dotted = format!("{short}...");
            if self.overlay.width_in(font, size, &dotted) < room {
                return self.label(at, colour, &dotted);
            }
        }
    }

    /// How wide a line in the game's typeface `font` is.
    pub fn line_width(&mut self, font: u32, text: &str) -> f32 {
        let face = self.fonts.face(font as usize, self.grown());
        let mut pen = Pen {
            overlay: self.overlay,
            front: self.fonts,
        };
        pen.width(face, text) / self.scale
    }

    /// One line in the game's typeface `font`, half way down `area`, its left end `across` of the
    /// space left over. It is made a little smaller if it does not quite fit in `area`; what
    /// still does not fit is cut off, as the game does (0x180DC3C80).
    pub fn line_in(
        &mut self,
        area: [f32; 4],
        font: u32,
        across: f32,
        colour: [f32; 4],
        text: &str,
    ) {
        /// The least it is made smaller to. Windows drew the letters a little narrower.
        const LEAST: f32 = 0.9;
        let area = self.place(area);
        let (font, height) = self.fonts.face(font as usize, self.grown());
        let mut pen = Pen {
            overlay: self.overlay,
            front: self.fonts,
        };
        let height = fitted(height, pen.width((font, height), text), area[2]).max(height * LEAST);
        // Letters are as tall as their box, give or take a pixel.
        let holds = [area[0], area[1] - 2.0, area[2] + 1.0, area[3] + 4.0];
        pen.clipped(holds, |pen| {
            pen.text((font, height), area, across, colour, text);
        });
    }

    /// Only what falls in `area` is drawn by `draw`.
    pub fn clipped(&mut self, area: [f32; 4], draw: impl FnOnce(&mut Self)) {
        let before = self.overlay.set_clip(Some(self.place(area)));
        draw(self);
        self.overlay.set_clip(before);
    }
}

/// A 32-bit Targa picture, plain or run-length coded, the only kinds the HUD's are: width, height
/// and RGBA rows from the top.
pub(crate) fn read_tga(bytes: &[u8]) -> Result<(u32, u32, Vec<u8>)> {
    let header = bytes.get(..18).ok_or("too short for a TGA picture")?;
    let number = |at: usize| u32::from(u16::from_le_bytes([header[at], header[at + 1]]));
    if header[1] != 0 || !matches!(header[2], 2 | 10) || header[16] != 32 {
        return Err("not a 32-bit TGA picture".into());
    }
    let (width, height) = (number(12), number(14));
    if width == 0 || height == 0 || width > 8192 || height > 8192 {
        return Err(format!("a TGA picture of {width} × {height}").into());
    }
    let (row, rows) = (width as usize * 4, height as usize);
    let data = bytes.get(18 + usize::from(header[0])..).unwrap_or_default();
    let unpacked = (header[2] == 10).then(|| unpack_runs(data, row * rows));
    let pixels = unpacked
        .as_deref()
        .unwrap_or(data)
        .get(..row * rows)
        .ok_or("the TGA picture is cut short")?;
    let from_top = header[17] & 0x20 != 0;
    let mut rgba = Vec::with_capacity(pixels.len());
    for index in 0..rows {
        let line = if from_top { index } else { rows - 1 - index };
        for &[b, g, r, a] in pixels[line * row..][..row].as_chunks::<4>().0 {
            rgba.extend([r, g, b, a]);
        }
    }
    Ok((width, height, rgba))
}

/// The pixels of a run-length coded Targa picture, as far as they go, up to `size` bytes or a
/// little over. Each packet has a count, less one, whose top bit says that one pixel stands for all.
fn unpack_runs(mut data: &[u8], size: usize) -> Vec<u8> {
    let mut pixels = Vec::new();
    while pixels.len() < size
        && let Some((&head, rest)) = data.split_first()
    {
        let count = usize::from(head & 0x7f) + 1;
        let repeated = head & 0x80 != 0;
        let length = if repeated { 4 } else { count * 4 };
        let Some((packet, rest)) = rest.split_at_checked(length) else {
            break;
        };
        pixels.extend(packet.repeat(if repeated { count } else { 1 }));
        data = rest;
    }
    pixels
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_picture_stored_bottom_up() {
        let mut bytes = vec![0; 18];
        (bytes[2], bytes[12], bytes[14], bytes[16]) = (2, 1, 2, 32);
        bytes.extend([1, 2, 3, 4, 5, 6, 7, 8]);
        let (width, height, rgba) = read_tga(&bytes).unwrap();
        assert_eq!((width, height), (1, 2));
        assert_eq!(rgba, [7, 6, 5, 8, 3, 2, 1, 4]);
        bytes.pop();
        assert!(read_tga(&bytes).is_err());
    }
    #[test]
    fn reads_a_run_length_coded_picture() {
        let mut bytes = vec![0; 18];
        (bytes[2], bytes[12], bytes[14], bytes[16]) = (10, 3, 1, 32);
        bytes.extend([0x81, 1, 2, 3, 4, 0x00, 5, 6, 7, 8]);
        let (width, height, rgba) = read_tga(&bytes).unwrap();
        assert_eq!((width, height), (3, 1));
        assert_eq!(rgba, [3, 2, 1, 4, 3, 2, 1, 4, 7, 6, 5, 8]);
        bytes.pop();
        assert!(read_tga(&bytes).is_err());
    }
}

//! What the route map needs beyond upright rectangles: lines, turned pictures and text, a clip
//! rectangle and typefaces of the caller's.

use super::{ATLAS, Font, Image, Overlay, Vertex, pixel_size};

/// How far letters reach above and below the baseline, as shares of their size, by the figures
/// Windows goes by (`usWinAscent` and `usWinDescent` of the `OS/2` table).
fn extents(bytes: &[u8]) -> Option<[f32; 2]> {
    let short = |at: usize| Some(u16::from_be_bytes(*bytes.get(at..)?.first_chunk()?));
    let table = |tag: &[u8; 4]| {
        let (entries, _) = bytes.get(12..)?.as_chunks::<16>();
        let mut entries = entries.iter().take(usize::from(short(4)?));
        let entry = entries.find(|entry| entry.starts_with(tag))?;
        Some(u32::from_be_bytes(*entry[8..].first_chunk()?) as usize)
    };
    let (windows, unit) = (table(b"OS/2")?, short(table(b"head")? + 18)?);
    let [above, below] = [short(windows + 74)?, short(windows + 76)?];
    (unit > 0 && above > 0).then(|| [above, below].map(|part| f32::from(part) / f32::from(unit)))
}

/// The same by the typeface's general figures.
pub(super) fn extents_of(font: &fontdue::Font) -> [f32; 2] {
    match font.horizontal_line_metrics(1.0) {
        Some(metrics) if metrics.ascent > metrics.descent => [metrics.ascent, -metrics.descent],
        _ => [0.9, 0.2],
    }
}

impl Overlay {
    /// Takes the typeface in a TrueType or OpenType file. `None` if it cannot be read.
    pub fn font(&mut self, bytes: &[u8]) -> Option<Font> {
        let settings = fontdue::FontSettings::default();
        let font = fontdue::Font::from_bytes(bytes, settings).ok()?;
        let extents = extents(bytes).unwrap_or_else(|| extents_of(&font));
        self.atlas.extents.push(extents);
        self.atlas.fonts.push(font);
        Some(Font(self.atlas.fonts.len() - 1))
    }

    /// The size to give for a line `height` pixels tall from the top of the tallest letters to
    /// the bottom of the lowest, which is how Windows names sizes.
    pub fn size_for_height(&self, font: Font, height: f32) -> f32 {
        let [above, below] = self.atlas.extents[font.0];
        // Whole pixels, as there.
        (height / (above + below)).floor().max(1.0)
    }

    /// From the top of a line to its baseline, pixels.
    pub(super) fn ascent(&self, font: Font, size: u16) -> f32 {
        f32::from(size) * self.atlas.extents[font.0][0]
    }

    /// From now on nothing outside `area` (left, top, width, height) is drawn. `None` for the
    /// whole picture. Returns what held before.
    pub fn set_clip(&mut self, area: Option<[f32; 4]>) -> Option<[f32; 4]> {
        let before = self.clip.map(|[l, t, r, b]| [l, t, r - l, b - t]);
        self.clip = area.map(|[x, y, w, h]| [x, y, x + w, y + h]);
        before
    }

    /// A line through `points`, `half` pixels to each side of them.
    pub fn line(&mut self, points: &[[f32; 2]], half: f32, colour: [f32; 4]) {
        let edges = edges(points, half);
        if edges.len() < 2 {
            return;
        }
        self.use_texture(0);
        let uv = self.solid;
        let corner = |position| Vertex {
            position,
            uv,
            colour,
        };
        for pair in edges.windows(2) {
            let ([a, b], [c, d]) = (pair[0].map(corner), pair[1].map(corner));
            self.vertices.extend([a, b, c, b, d, c]);
        }
    }

    /// A whole picture with its middle at `centre`, reaching `half` pixels across and along,
    /// turned so that its top points in `heading`: a unit vector, right and up.
    pub fn turned_sprite(
        &mut self,
        image: Image,
        centre: [f32; 2],
        half: [f32; 2],
        heading: [f32; 2],
        tint: [f32; 4],
    ) {
        if image.0 >= self.sizes.len() {
            return;
        }
        self.use_texture(image.0 + 1);
        let corners = turned([-half[0], -half[1], half[0], half[1]], heading, centre);
        self.push_corners(corners, [0.0, 0.0, 1.0, 1.0], tint);
    }

    /// Text whose line starts with its top left at `at` and runs in the direction `angle`,
    /// radians clockwise from the right.
    pub fn turned_text(
        &mut self,
        font: Font,
        at: [f32; 2],
        size: f32,
        angle: f32,
        colour: [f32; 4],
        text: &str,
    ) {
        let size = pixel_size(size);
        let baseline = self.ascent(font, size);
        // The way up from the line, right and up.
        let heading = [angle.sin(), angle.cos()];
        let mut pen = 0.0;
        for character in text.chars() {
            let Some(glyph) = self.atlas.glyph(character, font, size) else {
                continue;
            };
            let [left, top, width, height] = glyph.area.map(|part| part as f32);
            if width > 0.0 && height > 0.0 {
                let (x, y) = (pen + glyph.left, baseline - glyph.top);
                let corners = turned([x, y, x + width, y + height], heading, at);
                let uv = [left, top, width, height].map(|part| part / ATLAS as f32);
                self.use_texture(0);
                self.push_corners(corners, uv, colour);
            }
            pen += glyph.advance;
        }
    }

    /// A quad by its corners: top left, top right, bottom left, bottom right.
    fn push_corners(&mut self, corners: [[f32; 2]; 4], [u, v, du, dv]: [f32; 4], tint: [f32; 4]) {
        let uvs = [[u, v], [u + du, v], [u, v + dv], [u + du, v + dv]];
        let [a, b, c, d] = [0, 1, 2, 3].map(|at| Vertex {
            position: corners[at],
            uv: uvs[at],
            colour: tint,
        });
        self.vertices.extend([a, b, c, b, d, c]);
    }
}

/// The corners of a rectangle (left, top, right, bottom round the origin) turned so that up
/// becomes `heading` (right and up), then moved to `at`.
fn turned([l, t, r, b]: [f32; 4], [x, z]: [f32; 2], at: [f32; 2]) -> [[f32; 2]; 4] {
    [[l, t], [r, t], [l, b], [r, b]]
        .map(|[across, down]| [at[0] + across * z - down * x, at[1] + across * x + down * z])
}

/// The two sides of a line at each of its points. A corner gets the mean of the directions on
/// both sides of it, as the game has it, so a line is a little thinner there. Repeated points are
/// left out.
fn edges(points: &[[f32; 2]], half: f32) -> Vec<[[f32; 2]; 2]> {
    let mut kept: Vec<[f32; 2]> = Vec::with_capacity(points.len());
    for &point in points {
        if kept.last() != Some(&point) {
            kept.push(point);
        }
    }
    let normal = |a: [f32; 2], b: [f32; 2]| {
        let (x, y) = (b[0] - a[0], b[1] - a[1]);
        let long = x.hypot(y);
        [-y / long, x / long]
    };
    let mut sides = Vec::with_capacity(kept.len());
    for (index, &[x, y]) in kept.iter().enumerate() {
        let before = index.checked_sub(1).map(|at| normal(kept[at], [x, y]));
        let after = kept.get(index + 1).map(|&next| normal([x, y], next));
        let [nx, ny] = match (before, after) {
            (Some(a), Some(b)) => {
                let mean = [a[0] + b[0], a[1] + b[1]];
                let long = mean[0].hypot(mean[1]);
                // Straight back the way it came.
                if long < 1e-3 {
                    a
                } else {
                    mean.map(|part| part / long)
                }
            }
            (Some(only), None) | (None, Some(only)) => only,
            (None, None) => return Vec::new(),
        };
        let (dx, dy) = (nx * half, ny * half);
        sides.push([[x - dx, y - dy], [x + dx, y + dy]]);
    }
    sides
}

/// A clip rectangle as whole pixels of a picture of `size`: left, top, width, height. `None` if
/// nothing of it is inside.
pub(super) fn scissor(clip: Option<[f32; 4]>, (width, height): (u32, u32)) -> Option<[u32; 4]> {
    let Some([l, t, r, b]) = clip else {
        return Some([0, 0, width, height]);
    };
    let inside = |at: f32, most: u32| (at.round().max(0.0) as u32).min(most);
    let (x, y) = (inside(l, width), inside(t, height));
    let (w, h) = (
        inside(r, width).checked_sub(x)?,
        inside(b, height).checked_sub(y)?,
    );
    (w > 0 && h > 0).then_some([x, y, w, h])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_is_as_wide_as_asked() {
        let sides = edges(&[[0.0, 0.0], [10.0, 0.0], [10.0, 0.0], [20.0, 0.0]], 2.0);
        assert_eq!(
            sides,
            [
                [[0.0, -2.0], [0.0, 2.0]],
                [[10.0, -2.0], [10.0, 2.0]],
                [[20.0, -2.0], [20.0, 2.0]]
            ]
        );
        assert!(edges(&[[1.0, 1.0], [1.0, 1.0]], 2.0).is_empty());
        // Going back over itself must not divide by nothing.
        let back = edges(&[[0.0, 0.0], [10.0, 0.0], [0.0, 0.0]], 1.0);
        assert!(back.iter().flatten().flatten().all(|part| part.is_finite()));
    }

    #[test]
    fn the_top_of_a_picture_points_where_it_heads() {
        // Up stays as it is.
        let square = [-1.0, -2.0, 1.0, 2.0];
        assert_eq!(turned(square, [0.0, 1.0], [0.0; 2])[0], [-1.0, -2.0]);
        // Heading right, the top left corner is at the upper right.
        assert_eq!(turned(square, [1.0, 0.0], [0.0; 2])[0], [2.0, -1.0]);
    }

    #[test]
    fn clips_stay_inside_the_picture() {
        let size = (100, 50);
        assert_eq!(scissor(None, size), Some([0, 0, 100, 50]));
        let over = Some([-5.0, 10.0, 200.0, 20.0]);
        assert_eq!(scissor(over, size), Some([0, 10, 100, 10]));
        assert_eq!(scissor(Some([120.0, 0.0, 130.0, 9.0]), size), None);
        assert_eq!(scissor(Some([20.0, 0.0, 10.0, 9.0]), size), None);
    }
}

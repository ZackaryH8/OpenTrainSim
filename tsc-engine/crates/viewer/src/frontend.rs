//! The game's own look for the screens over the drive: its pictures, its typefaces, and a pen that
//! draws with them. The route map and the task list are made of these.

use std::path::Path;

use render::{Font, Image, Overlay, Renderer};

/// Left, top, width and height, pixels.
pub type Rect = [f32; 4];
/// Part of a picture: left, top, right and bottom as shares of it.
pub type Uv = [f32; 4];
/// A typeface and the height of its lines, pixels.
pub type Face = (Font, f32);

/// The black behind lists and texts.
const SHADE: [f32; 4] = [0.0, 0.0, 0.0, 70.0 / 128.0];

/// The game's pictures of its screens.
#[derive(Debug, Clone, Copy)]
pub enum Sheet {
    Frontend,
    Icons,
    Highlight,
    Backgrounds,
    Actions,
    Close,
    Targets,
}

/// Their files in `data/textures/frontend`, in the order of [`Sheet`].
const FILES: [&str; 7] = [
    "2013_ui_frontend",
    "2013_ui_HUD_icons",
    "2013_SmoothListBoxHighlight",
    "2013_ui_HUD_backgrounds",
    "2013_ui_HUD_Action_Icons",
    "ui_bg_02",
    "IDO_Marker_Icons1",
];

impl Sheet {
    /// Its width and height, pixels.
    fn size(self) -> [f32; 2] {
        match self {
            Self::Frontend | Self::Targets => [1024.0; 2],
            Self::Icons => [256.0; 2],
            Self::Highlight => [64.0; 2],
            Self::Backgrounds | Self::Close => [1024.0, 512.0],
            Self::Actions => [512.0; 2],
        }
    }
}

/// The pictures and typefaces, on the graphics card.
pub struct Frontend {
    /// `None` where the game's file cannot be read.
    sheets: [Option<Image>; FILES.len()],
    regular: Font,
    bold: Font,
    verdana: Font,
}

impl Frontend {
    /// Loads `wanted` from the game's folder.
    pub fn load(game: &Path, wanted: &[Sheet], overlay: &mut Overlay, renderer: &Renderer) -> Self {
        let mut sheets = [None; FILES.len()];
        for &sheet in wanted {
            let path = game.join(format!(
                "data/textures/frontend/{}.tga",
                FILES[sheet as usize]
            ));
            let picture = assets::read_file(&path)
                .map_err(Box::<dyn std::error::Error>::from)
                .and_then(|bytes| crate::hud::read_tga(&bytes));
            match picture {
                Ok((width, height, rgba)) => {
                    sheets[sheet as usize] = Some(overlay.image(renderer, width, height, &rgba));
                }
                Err(error) => eprintln!("{}: {error}", path.display()),
            }
        }
        // Windows' own. Where it is not, Wine has the game use its Arial instead.
        let verdana = std::fs::read("C:/Windows/Fonts/verdana.ttf");
        let verdana = verdana.ok().and_then(|bytes| overlay.font(&bytes));
        let mut font = |name: &str, otherwise| {
            assets::read_file(game.join("data/font").join(name))
                .ok()
                .and_then(|bytes| overlay.font(&bytes))
                .unwrap_or(otherwise)
        };
        Self {
            sheets,
            regular: font("Exo-Regular.otf", Font::REGULAR),
            bold: font("Exo-Bold.otf", Font::BOLD),
            verdana: verdana.unwrap_or(Font::REGULAR),
        }
    }

    /// No pictures at all.
    #[cfg(test)]
    pub fn none() -> Self {
        Self {
            sheets: [None; FILES.len()],
            regular: Font::REGULAR,
            bold: Font::BOLD,
            verdana: Font::REGULAR,
        }
    }

    pub fn verdana(&self) -> Font {
        self.verdana
    }

    fn sheet(&self, sheet: Sheet) -> Option<Image> {
        self.sheets[sheet as usize]
    }

    /// One of the game's typefaces by its number, `grown` times its own size.
    pub fn face(&self, number: usize, grown: f32) -> Face {
        const HEIGHTS: [f32; 18] = [
            10.0, 12.0, 14.0, 16.0, 18.0, 20.0, 24.0, 30.0, 40.0, 10.0, 12.0, 14.0, 16.0, 18.0,
            20.0, 24.0, 30.0, 40.0,
        ];
        // The first five are Arial, which the overlay's own typeface stands in for.
        let font = match number {
            0..=4 => Font::REGULAR,
            5..=8 => self.regular,
            _ => self.bold,
        };
        // Whole pixels, as the game asks for.
        let height = HEIGHTS[number.min(HEIGHTS.len() - 1)] * grown;
        (font, (height + 0.5).floor())
    }
}

/// Draws the parts of a screen.
pub struct Pen<'a> {
    pub overlay: &'a mut Overlay,
    pub front: &'a Frontend,
}

impl Pen<'_> {
    /// Part of one of the game's pictures.
    pub fn sprite(&mut self, sheet: Sheet, uv: Uv, to: Rect, tint: [f32; 4]) {
        if let Some(image) = self.front.sheet(sheet) {
            let [w, h] = sheet.size();
            let [l, t, r, b] = [uv[0] * w, uv[1] * h, uv[2] * w, uv[3] * h];
            self.overlay.sprite(image, [l, t, r - l, b - t], to, tint);
        }
    }

    /// The black behind lists and texts.
    pub fn shade(&mut self, [x, y, w, h]: Rect) {
        self.overlay.rect(x, y, w, h, SHADE);
    }

    /// How wide a line of text is, pixels.
    pub fn width(&mut self, (font, height): Face, text: &str) -> f32 {
        let size = self.overlay.size_for_height(font, height);
        self.overlay.width_in(font, size, text)
    }

    /// A line of text half way down `area`, its left end `across` of the space left over.
    pub fn text(&mut self, face: Face, area: Rect, across: f32, colour: [f32; 4], text: &str) {
        let (font, height) = face;
        let size = self.overlay.size_for_height(font, height);
        let x = (area[0] + (area[2] - self.width(face, text)) * across).round();
        let y = (area[1] + (area[3] - height) / 2.0).round();
        self.overlay.text_in(font, x, y, size, colour, text);
    }

    /// `text`, ended early with dots if it is wider than `width`.
    pub fn shortened(&mut self, face: Face, width: f32, text: &str) -> String {
        if self.width(face, text) <= width {
            return text.to_owned();
        }
        let mut short = text.to_owned();
        while short.pop().is_some() {
            let dotted = format!("{}...", short.trim_end());
            if self.width(face, &dotted) <= width {
                return dotted;
            }
        }
        String::new()
    }

    /// Only what falls in `area` is drawn by `draw`.
    pub fn clipped(&mut self, area: Rect, draw: impl FnOnce(&mut Self)) {
        let before = self.overlay.set_clip(Some(area));
        // Inside what already holds.
        if let Some([x, y, w, h]) = before {
            let (l, t) = (area[0].max(x), area[1].max(y));
            let r = (area[0] + area[2]).min(x + w);
            let b = (area[1] + area[3]).min(y + h);
            self.overlay
                .set_clip(Some([l, t, (r - l).max(0.0), (b - t).max(0.0)]));
        }
        draw(self);
        self.overlay.set_clip(before);
    }

    /// The picture behind the selected row: its corners keep their size.
    pub fn highlight(&mut self, [x, y, w, h]: Rect, alpha: f32) {
        const EDGE: f32 = 16.0;
        let edge = EDGE.min(w / 2.0).min(h / 2.0);
        let cuts = [0.0, 0.25, 0.75, 1.0];
        let columns = [x, x + edge, x + w - edge, x + w];
        let lines = [y, y + edge, y + h - edge, y + h];
        for (column, across) in columns.windows(2).enumerate() {
            for (line, down) in lines.windows(2).enumerate() {
                let uv = [cuts[column], cuts[line], cuts[column + 1], cuts[line + 1]];
                let to = [across[0], down[0], across[1] - across[0], down[1] - down[0]];
                self.sprite(Sheet::Highlight, uv, to, [1.0, 1.0, 1.0, alpha]);
            }
        }
    }
}

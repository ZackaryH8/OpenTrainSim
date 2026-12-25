//! The pictures and typefaces of the map and of the screen round it, from the game's folder.

use std::collections::HashMap;
use std::path::Path;

use assets::Library;
use render::{Font, Image, Overlay, Renderer};
use world::{MapBlueprint, MapSprite};

/// A typeface and the height of its lines, pixels.
pub type Face = (Font, f32);

/// Pictures of the screen round the map. `None` where the game's file cannot be read.
#[derive(Clone, Copy)]
pub enum Sheet {
    Frontend,
    Icons,
    Highlight,
}

impl Sheet {
    /// Its width and height, pixels.
    pub fn side(self) -> f32 {
        match self {
            Self::Frontend => 1024.0,
            Self::Icons => 256.0,
            Self::Highlight => 64.0,
        }
    }
}

pub struct Art {
    sheets: [Option<Image>; 3],
    /// The map's own pictures by their names in the blueprint.
    icons: HashMap<String, Option<Image>>,
    regular: Font,
    bold: Font,
}

impl Art {
    pub fn load(
        look: &MapBlueprint,
        library: &Library,
        game: &Path,
        overlay: &mut Overlay,
        renderer: &Renderer,
    ) -> Self {
        let sheets = [
            "2013_ui_frontend",
            "2013_ui_HUD_icons",
            "2013_SmoothListBoxHighlight",
        ]
        .map(|name| {
            let path = game.join(format!("data/textures/frontend/{name}.tga"));
            let picture = assets::read_file(&path)
                .map_err(Box::<dyn std::error::Error>::from)
                .and_then(|bytes| crate::hud::read_tga(&bytes));
            match picture {
                Ok((width, height, rgba)) => Some(overlay.image(renderer, width, height, &rgba)),
                Err(error) => {
                    eprintln!("{}: {error}", path.display());
                    None
                }
            }
        });
        let mut icons = HashMap::new();
        let names = sprites(look).flat_map(|sprite| [&sprite.texture, &sprite.highlighted]);
        for name in names.flatten() {
            icons.entry(name.clone()).or_insert_with(|| {
                let path = library.find_texture("", name)?;
                let texture = assets::read_texture(&assets::read_file(path).ok()?).ok()?;
                let (width, height) = (texture.mips.first()?.width, texture.mips.first()?.height);
                Some(overlay.image(renderer, width, height, &texture.rgba()?))
            });
        }
        let mut font = |name: &str, otherwise| {
            assets::read_file(game.join("data/font").join(name))
                .ok()
                .and_then(|bytes| overlay.font(&bytes))
                .unwrap_or(otherwise)
        };
        Self {
            sheets,
            icons,
            regular: font("Exo-Regular.otf", Font::REGULAR),
            bold: font("Exo-Bold.otf", Font::BOLD),
        }
    }

    /// No pictures at all.
    #[cfg(test)]
    pub fn none() -> Self {
        Self {
            sheets: [None; 3],
            icons: HashMap::new(),
            regular: Font::REGULAR,
            bold: Font::BOLD,
        }
    }

    pub fn sheet(&self, sheet: Sheet) -> Option<Image> {
        self.sheets[sheet as usize]
    }

    /// The picture to draw, or `None` for one that is never drawn.
    pub fn icon(&self, sprite: &MapSprite, highlighted: bool) -> Option<Image> {
        let own = sprite.texture.as_ref();
        let name = sprite.highlighted.as_ref().filter(|_| highlighted).or(own);
        *self.icons.get(name?)?
    }

    /// One of the game's typefaces by its number, for a screen this tall: grows with it, but
    /// only half as much past the size the game was drawn for.
    pub fn face(&self, number: usize, screen_height: f32) -> Face {
        const HEIGHTS: [f32; 18] = [
            10.0, 12.0, 14.0, 16.0, 18.0, 20.0, 24.0, 30.0, 40.0, 10.0, 12.0, 14.0, 16.0, 18.0,
            20.0, 24.0, 30.0, 40.0,
        ];
        let grown = screen_height / 768.0;
        let grown = if grown > 1.0 {
            1.0 + (grown - 1.0) / 2.0
        } else {
            grown
        };
        // The first five are Arial, which the overlay's own typeface stands in for.
        let font = match number {
            0..=4 => Font::REGULAR,
            5..=8 => self.regular,
            _ => self.bold,
        };
        (font, HEIGHTS[number.min(HEIGHTS.len() - 1)] * grown)
    }
}

fn sprites(look: &MapBlueprint) -> impl Iterator<Item = &MapSprite> {
    look.signals.iter().chain([
        &look.milepost,
        &look.whistle,
        &look.player_train,
        &look.player_carriage,
        &look.diesel,
        &look.coal,
        &look.container,
        &look.bulk,
        &look.water,
        &look.portal,
        &look.junction,
        &look.stopping,
    ])
}

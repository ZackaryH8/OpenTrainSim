//! The pictures and typefaces of the map and of the screen round it, from the game's folder.

use std::collections::HashMap;
use std::path::Path;

use assets::Library;
use render::{Image, Overlay, Renderer};
use world::{MapBlueprint, MapSprite};

pub use crate::frontend::Face;
use crate::frontend::{Frontend, Sheet};

pub struct Art {
    pub front: Frontend,
    /// The map's own pictures by their names in the blueprint.
    icons: HashMap<String, Option<Image>>,
}

impl Art {
    pub fn load(
        look: &MapBlueprint,
        library: &Library,
        game: &Path,
        overlay: &mut Overlay,
        renderer: &Renderer,
    ) -> Self {
        let sheets = [Sheet::Frontend, Sheet::Icons, Sheet::Highlight];
        let front = Frontend::load(game, &sheets, overlay, renderer);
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
        Self { front, icons }
    }

    /// No pictures at all.
    #[cfg(test)]
    pub fn none() -> Self {
        Self {
            front: Frontend::none(),
            icons: HashMap::new(),
        }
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
        let grown = screen_height / 768.0;
        let grown = if grown > 1.0 {
            1.0 + (grown - 1.0) / 2.0
        } else {
            grown
        };
        self.front.face(number, grown)
    }
}

fn sprites(look: &MapBlueprint) -> impl Iterator<Item = &MapSprite> {
    look.signals.iter().chain([
        &look.milepost,
        &look.whistle,
        &look.player_train,
        &look.player_carriage,
        &look.other_train,
        &look.other_carriage,
        &look.diesel,
        &look.coal,
        &look.container,
        &look.bulk,
        &look.water,
        &look.portal,
        &look.junction,
        &look.stopping,
        &look.reversing,
    ])
}

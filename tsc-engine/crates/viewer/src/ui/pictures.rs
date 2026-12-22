//! The route and engine pictures, decoded the first time they are shown.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use render::{Image, Overlay, Renderer};

/// Wider or taller pictures are shrunk to this, so that a list of them stays small on the GPU.
const LARGEST: u32 = 640;

#[derive(Default)]
pub struct Pictures {
    loaded: HashMap<PathBuf, Option<(Image, [u32; 2])>>,
}

impl Pictures {
    /// The picture and its size in pixels; `None` if the file cannot be read.
    pub fn get(
        &mut self,
        path: &Path,
        overlay: &mut Overlay,
        renderer: &Renderer,
    ) -> Option<(Image, [u32; 2])> {
        if let Some(&picture) = self.loaded.get(path) {
            return picture;
        }
        let picture = read(path).map(|(size, rgba)| {
            let image = overlay.image(renderer, size[0], size[1], &rgba);
            (image, size)
        });
        self.loaded.insert(path.to_owned(), picture);
        picture
    }
}

/// Many of the game's `image.png` files are JPEGs, so the format is told from the contents.
fn read(path: &Path) -> Option<([u32; 2], Vec<u8>)> {
    let mut picture = image::ImageReader::new(std::io::Cursor::new(assets::read_file(path).ok()?))
        .with_guessed_format()
        .ok()?
        .decode()
        .ok()?;
    if picture.width() > LARGEST || picture.height() > LARGEST {
        picture = picture.thumbnail(LARGEST, LARGEST);
    }
    let picture = picture.into_rgba8();
    Some(([picture.width(), picture.height()], picture.into_raw()))
}

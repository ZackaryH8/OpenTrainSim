//! Reading the sky dome's model and pictures from the game's assets.

use assets::{Library, Texture};
use render::{Renderer, SkySprite};
use world::SkyBlueprint;

/// What tells one sky blueprint's dome and pictures in a season from another's.
pub(super) fn key(sky: &SkyBlueprint, season: i32) -> String {
    format!(
        "{:?}",
        (&sky.dome, &sky.sun_sprite, &sky.moon_sprite, season)
    )
}

fn texture(library: &Library, folder: &str, name: &str, season: i32) -> Option<Texture> {
    let path = assets::find_in_season(name, season, |name| library.find_texture(folder, name))?;
    let read = assets::read_file(path)
        .map_err(Box::<dyn std::error::Error>::from)
        .and_then(|bytes| Ok(assets::read_texture(&bytes)?));
    read.inspect_err(|error| eprintln!("{name}: {error}")).ok()
}

/// A sprite whose picture cannot be read has no size.
fn sprite(library: &Library, sprite: &world::SkySprite, season: i32) -> SkySprite {
    let found = texture(library, "", &sprite.texture, season);
    let half_size = found.as_ref().map_or(0.0, |_| sprite.half_size);
    let clear = || Texture {
        format: assets::PixelFormat::Bgra8,
        mips: vec![assets::Image {
            width: 1,
            height: 1,
            data: vec![0; 4],
        }],
    };
    SkySprite {
        texture: found.unwrap_or_else(clear),
        radius: sprite.radius,
        half_size,
    }
}

/// Gives the renderer the dome of `sky`. Without its model the sky stays one colour.
pub(super) fn load(library: &Library, sky: &SkyBlueprint, season: i32, renderer: &mut Renderer) {
    let Some((path, folder)) = library.find_model(&sky.dome) else {
        eprintln!("sky dome not found: {}", sky.dome);
        return;
    };
    let model = assets::read_file(&path)
        .map_err(Box::<dyn std::error::Error>::from)
        .and_then(|bytes| {
            let key = library.model_key(&sky.dome);
            Ok(assets::read_model_with_key(&bytes, key.as_deref())?)
        });
    match model {
        Ok(model) => renderer.set_sky_model(
            &model,
            &mut |name| texture(library, folder, name, season),
            &sprite(library, &sky.sun_sprite, season),
            &sprite(library, &sky.moon_sprite, season),
        ),
        Err(error) => eprintln!("{}: {error}", path.display()),
    }
}

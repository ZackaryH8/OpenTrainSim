//! The open sky of a SilverLining weather: its pictures and stars from `data/SilverLining`, and how
//! the renderer is told of it.

use std::path::{Path, PathBuf};

use assets::Library;
use atmosphere::{Heavens, Planet};
use environment::LibrarySky;
use render::{OpenSky, OpenSkyArt, Star};

use super::tga;

/// The library's folder.
pub(super) fn folder(library: &Library) -> PathBuf {
    let game = library.root().parent().unwrap_or(library.root());
    game.join("data/SilverLining")
}

/// Whether the library's files are there.
pub(super) fn is_there(folder: &Path) -> bool {
    ["starcat.csv", "sun.tga", "stratus.tga"]
        .iter()
        .all(|name| folder.join(name).is_file())
}

/// The sky's pictures, with that of the moon of this number, and the stars.
pub(super) fn art(folder: &Path, moon: u32) -> Option<OpenSkyArt> {
    let picture = |name: &str| tga::texture(&folder.join(name));
    let catalogue = std::fs::read_to_string(folder.join("starcat.csv"));
    Some(OpenSkyArt {
        glow: picture("radial-glow.tga")?,
        sun: picture("sun.tga")?,
        moon: picture(&format!("moonday{moon}.tga"))?,
        lens: picture("lensflare/hex.tga")?,
        stars: stars(&catalogue.unwrap_or_default()),
    })
}

/// How bright a star of this magnitude is drawn.
fn brightness(magnitude: f64) -> f32 {
    /// `star-magnitude-adjustment`.
    const MORE: f64 = -2.0;
    let light = 100_f64.powf(-(magnitude + MORE) / 5.0);
    (light / (light.powf(2.0 / 3.0) + 0.02)) as f32
}

/// The stars of a catalogue: a line for each with its magnitude, its right ascension and
/// declination in radians, and its red, green and blue. They move too little to matter.
fn stars(catalogue: &str) -> Vec<Star> {
    catalogue
        .lines()
        .filter_map(|line| {
            let mut parts = line.split(',').map(|part| part.trim().parse::<f64>());
            let mut next = || parts.next()?.ok();
            let [magnitude, ascension, declination] = [next()?, next()?, next()?];
            let colour = [next()?, next()?, next()?];
            let (sine, cosine) = ascension.sin_cos();
            let (up, level) = declination.sin_cos();
            let bright = brightness(magnitude);
            // The last line has no star.
            (magnitude < 100.0).then(|| Star {
                towards: [cosine * level, sine * level, up].map(|part| part as f32),
                colour: colour.map(|part| (part / 255.0) as f32 * bright),
            })
        })
        .collect()
}

fn planet(planet: Planet) -> Star {
    Star {
        towards: planet.towards.as_vec3().to_array(),
        colour: [brightness(planet.magnitude); 3],
    }
}

/// What the renderer draws of `sky`. Fog reaches `fog_amount` into it.
pub(super) fn open_sky(sky: &LibrarySky, fog_amount: f32) -> OpenSky {
    let air = sky.air();
    let Heavens {
        phase,
        stars,
        planets,
        ..
    } = sky.heavens();
    let (sun, glow) = air.disc();
    OpenSky {
        terms: *air.sky(),
        sun: sun.as_vec3().to_array(),
        glow: glow as f32,
        moon: air.moon_disc().as_vec3().to_array(),
        waxing: *phase < std::f64::consts::PI,
        stars: air.shows_stars().then(|| stars.as_mat3()),
        planets: planets.map(planet),
        fog_amount,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_catalogue_has_a_line_for_each_star() {
        let found = stars("2.0, 0.0, 0.0, 255, 0, 255, 0, 0\n9999, -1, -1, 0, 0, 0, 0, 0\nx\n");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].towards, [1.0, 0.0, 0.0]);
        // Magnitude 0 once it is brightened.
        assert!((found[0].colour[0] - 1.0 / 1.02).abs() < 1e-6);
        assert_eq!(found[0].colour[1], 0.0);
    }

    #[test]
    fn faint_stars_are_dim() {
        assert!(brightness(5.0) < brightness(1.0) / 2.0);
    }
}

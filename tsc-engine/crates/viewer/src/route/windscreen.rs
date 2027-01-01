//! Rain on the windows of the cab: which glass belongs to which wiper pair, and the drops on it.
//!
//! Spec: `tsc-spec/specs/windscreen-rain.md`.

use assets::{Library, Model, PixelFormat};
use environment::windscreen::{Bead, Glass, Mask, Pane, Picture, Shower};
use glam::{DVec3, Vec2};
use render::{DROPS_TEXTURE, DropMap, GlassDrop, GpuTexture, Placement, Uploader, Windscreen};
use world::WiperPair;

use crate::drive::Drive;
use crate::surroundings::Surroundings;

/// Seconds of its way that a running drop is drawn long.
const TAIL: f32 = 0.025;
/// How much narrower a running drop is than a resting one.
const RUNNING: f32 = 0.7;
/// `PrecipitationType` of what wets the glass: rain and sleet.
// ASSUMPTION(Q164): not hail and snow, and nothing under a roof.
const WETS: [i32; 2] = [0, 1];

/// The glass of one wiper pair.
struct Wet {
    /// Which pair of the vehicle's.
    pair: usize,
    pane: Pane,
    map: DropMap,
    drops: Vec<GlassDrop>,
}

/// All windows of the cab that rain can be on.
#[derive(Default)]
pub(super) struct Windscreens {
    wet: Vec<Wet>,
    /// Where the vehicle was, to tell how fast it goes.
    before: Option<DVec3>,
    /// Whether the maps are drawn this frame, and whether they had drops on them the last time. Then
    /// they are drawn once more after the last has dried.
    shown: bool,
    wetted: bool,
}

impl Windscreens {
    /// Finds the glass of `pairs` in the cab's model, and gives its materials the names of the maps
    /// that [`texture`](Self::texture) then has.
    pub fn new(
        library: &Library,
        pairs: &[WiperPair],
        model: &mut Model,
        uploader: &Uploader,
    ) -> Self {
        let mut new = Self::default();
        for material in &mut model.materials {
            let shader = material.shader.to_ascii_lowercase();
            if !shader.starts_with("trainglassweathereffects") {
                continue;
            }
            let Some(pair) = pair_of(&material.name, &material.textures, pairs) else {
                continue;
            };
            let known = new.wet.iter().position(|wet| wet.pair == pair);
            let index = known.unwrap_or_else(|| {
                new.wet.push(Wet {
                    pair,
                    pane: pane(library, &pairs[pair]),
                    map: DropMap::new(uploader),
                    drops: Vec::new(),
                });
                new.wet.len() - 1
            });
            material.textures.resize(2, String::new());
            material.textures[1] = format!("{DROPS_TEXTURE}{index}");
        }
        new
    }

    /// The map with this name.
    pub fn texture(&self, name: &str) -> Option<GpuTexture> {
        let index: usize = name.strip_prefix(DROPS_TEXTURE)?.parse().ok()?;
        Some(self.wet.get(index)?.map.texture())
    }

    /// Lets it rain on the glass for `seconds`, in which the vehicle got to `place`.
    pub fn advance(
        &mut self,
        seconds: f64,
        drive: &Drive,
        place: Option<Placement>,
        surroundings: &Surroundings,
    ) {
        /// No train is as fast, metres a second: it was put somewhere else.
        const FASTEST: f32 = 200.0;
        if self.wet.is_empty() || seconds <= 0.0 {
            return;
        }
        let before = std::mem::replace(&mut self.before, place.map(|place| place.position));
        let motion = place.zip(before).map(|(place, before)| {
            let moved = (place.position - before) / seconds;
            place.axes.transpose() * moved.as_vec3()
        });
        let conditions = surroundings.conditions();
        let rains = !surroundings.sheltered() && WETS.contains(&conditions.precipitation_type);
        let shower = Shower {
            density: if rains {
                conditions.precipitation_density
            } else {
                0.0
            },
            motion: motion
                .filter(|motion| motion.length() < FASTEST)
                .unwrap_or_default(),
        };
        for wet in &mut self.wet {
            let blades = [0, 1].map(|blade| drive.wiper(wet.pair as i32, blade));
            wet.pane.advance(seconds as f32, shower, blades);
        }
    }

    /// Makes ready what [`drawn`](Self::drawn) gives. Call it once a frame.
    pub fn prepare(&mut self) {
        let any = self.wet.iter().any(|wet| !wet.pane.beads().is_empty());
        self.shown = std::mem::replace(&mut self.wetted, any) || any;
        if !self.shown {
            return;
        }
        for wet in &mut self.wet {
            wet.drops.clear();
            wet.drops.extend(wet.pane.beads().iter().map(drawn));
        }
    }

    /// The windows with rain on them in this frame.
    pub fn drawn(&self) -> Vec<Windscreen<'_>> {
        let wet = self.wet.iter().filter(|_| self.shown);
        wet.map(|wet| Windscreen {
            map: &wet.map,
            drops: &wet.drops,
        })
        .collect()
    }
}

fn drawn(bead: &Bead) -> GlassDrop {
    let radius = bead.radius();
    let way = bead.velocity.normalize_or_zero();
    let running = bead.velocity != Vec2::ZERO;
    GlassDrop {
        at: bead.at.into(),
        along: (way * radius + bead.velocity * TAIL).into(),
        radius: if running { radius * RUNNING } else { radius },
    }
}

/// The name of a texture without its folder, size and ending.
fn stem(name: &str) -> String {
    let file = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let file = file.rsplit(']').next().unwrap_or(file);
    let file = file.split('.').next().unwrap_or(file);
    file.to_ascii_lowercase()
}

/// Which of `pairs` wipes the glass of a material.
// ASSUMPTION(Q165): the pair whose normals the material also names, and among several the one with
// the number at the end of the material's name, `weatherglass_1` for the first.
fn pair_of(material: &str, textures: &[String], pairs: &[WiperPair]) -> Option<usize> {
    let (_, number) = material.rsplit_once('_')?;
    let digits = number.split(|c: char| !c.is_ascii_digit()).next()?;
    let numbered = digits.parse::<usize>().ok().and_then(|n| n.checked_sub(1));
    let numbered = numbered.filter(|&index| index < pairs.len());
    let textures: Vec<_> = textures.iter().map(|name| stem(name)).collect();
    let named: Vec<_> = (0..pairs.len())
        .filter(|&index| {
            let normals = stem(&pairs[index].normals);
            !normals.is_empty() && textures.contains(&normals)
        })
        .collect();
    match numbered {
        Some(index) if named.is_empty() || named.contains(&index) => Some(index),
        _ => named.first().copied(),
    }
}

fn pane(library: &Library, pair: &WiperPair) -> Pane {
    let mask = read(library, &pair.mask);
    let masks = mask.map_or([None, None], |(picture, has_alpha)| {
        let [a, b] = Mask::read(&picture);
        [a, b.filter(|_| has_alpha)]
    });
    let normals = read(library, &pair.normals).map(|(picture, _)| picture);
    Pane::new(Glass::new(normals), masks)
}

/// The texture with this name, and whether it has an alpha channel.
fn read(library: &Library, name: &str) -> Option<(Picture, bool)> {
    if name.is_empty() {
        return None;
    }
    let read = || -> crate::loader::Result<_> {
        let path = library.find_texture("", name).ok_or("not found")?;
        let texture = assets::read_texture(&assets::read_file(&path)?)?;
        let mip = texture.mips.first().ok_or("empty")?;
        let rgba = texture.rgba().ok_or("cannot be decoded")?;
        let picture = Picture::new(mip.width, mip.height, rgba).ok_or("empty")?;
        Ok((picture, texture.format != PixelFormat::Bgrx8))
    };
    read()
        .inspect_err(|error| eprintln!("wiper texture {name}: {error}"))
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pair(normals: &str) -> WiperPair {
        WiperPair {
            normals: normals.to_owned(),
            ..WiperPair::default()
        }
    }

    #[test]
    fn glass_finds_its_wipers() {
        let pairs = [pair(r"A\Cab\[00]left_nm"), pair(r"A\Cab\right_nm")];
        let names = |name: &str| [r"..\glass".to_owned(), name.to_owned()];
        let of = |material: &str, name: &str| pair_of(material, &names(name), &pairs);
        assert_eq!(of("weatherglass_1", "Left_NM"), Some(0));
        assert_eq!(of("weatherglass_02", r"textures\right_nm"), Some(1));
        // The number says one and the normals the other.
        assert_eq!(of("weatherglass_1", "right_nm"), Some(1));
        // Only one of them says anything.
        assert_eq!(of("weatherglass_2", "other"), Some(1));
        assert_eq!(of("weatherglass_7", "left_nm"), Some(0));
        assert_eq!(of("weatherglass_7", "other"), None);
        assert_eq!(of("weatherglass_1", ""), Some(0));
        assert_eq!(pair_of("weatherglass_1", &[], &[]), None);
    }
}

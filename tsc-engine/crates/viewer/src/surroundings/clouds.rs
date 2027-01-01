//! The cloud layers of a SilverLining weather: making them, and telling the renderer how they look.

use std::path::Path;

use atmosphere::{Heap, Random, clouds};
use environment::{CloudTravel, Conditions, LibrarySky, SeenLayer};
use glam::{DVec2, DVec3, Vec3};
use render::{CloudArt, CloudLayer, CloudLook, Renderer};
use saves::Archive;
use world::{CloudType, SilverLiningType, SilverLiningWeather};

use super::tga;

/// The layers on the GPU, and where the wind has carried them.
#[derive(Default)]
pub(super) struct Clouds {
    /// Those of all the weather's types in the file's order, or `None` if they have not been made.
    layers: Option<Vec<Option<CloudLayer>>>,
    /// Which of them are seen, the farthest first.
    seen: Vec<usize>,
    travel: CloudTravel,
    /// Seconds since they began to turn.
    turning: f64,
}

/// The wind that leans a heap whose base is `base` metres up, in m/s east and north.
fn lean(kind: &SilverLiningType, base: f32) -> DVec2 {
    let [low, high] = kind.wind_altitude;
    if !(low..high).contains(&base) {
        return DVec2::ZERO;
    }
    let (sine, cosine) = f64::from(kind.wind_direction).sin_cos();
    DVec2::new(sine, -cosine) * f64::from(kind.wind_speed)
}

/// Makes every layer of `weather`, one after another, as they share their random numbers.
fn make(
    renderer: &Renderer,
    folder: &Path,
    weather: &SilverLiningWeather,
) -> Vec<Option<CloudLayer>> {
    let mut random = Random::default();
    let mut made = Vec::new();
    for kind in &weather.types {
        for layer in &kind.layers {
            let picture = |name: &str| tga::texture(&folder.join(name));
            let heap = |heap: Heap, random: &mut Random| {
                let wind = lean(kind, layer.base_altitude);
                let [thickness, density] = [layer.thickness, layer.density].map(f64::from);
                let clouds = clouds(heap, thickness, density, wind, random);
                CloudLayer::new(renderer, CloudArt::Heaps(&clouds, heap.habit()))
            };
            made.push(match layer.cloud_type {
                // ASSUMPTION(Q153): none of the game's weathers has one that ends somewhere.
                _ if !layer.infinite => None,
                CloudType::Stratus => picture("stratus.tga")
                    .and_then(|picture| CloudLayer::new(renderer, CloudArt::Deck(&picture))),
                CloudType::CirrusFibratus | CloudType::Cirrocumulus => {
                    let name = match (layer.cloud_type, random.up_to(1)) {
                        (CloudType::Cirrocumulus, _) => "cirrocumulus.tga",
                        (_, 0) => "cirrus.tga",
                        _ => "cirrus2.tga",
                    };
                    picture(name)
                        .and_then(|picture| CloudLayer::new(renderer, CloudArt::Veil(&picture)))
                }
                CloudType::CumulusMediocris => heap(Heap::Mediocris, &mut random),
                CloudType::CumulusCongestus => heap(Heap::Congestus, &mut random),
                // ASSUMPTION(Q153): nor one of these.
                CloudType::CumulonimbusCappilatus | CloudType::Stratocumulus => None,
            });
        }
    }
    made
}

impl Clouds {
    /// Forgets the layers of the weather before.
    pub fn begin(&mut self) {
        *self = Self::default();
    }

    /// Lets the wind carry them for `seconds`.
    pub fn advance(&mut self, seconds: f32, conditions: &Conditions, layers: &[SeenLayer]) {
        self.travel.advance(seconds, conditions, layers);
        self.turning += f64::from(seconds);
    }

    pub fn keep(&mut self, archive: &mut Archive) {
        self.travel.keep(archive);
    }

    /// Gives the renderer the layers as they look from `eye`, those that are `seen`.
    pub fn prepare(
        &mut self,
        renderer: &Renderer,
        folder: &Path,
        weather: &SilverLiningWeather,
        seen: &[SeenLayer],
        sky: &LibrarySky,
        eye: DVec3,
    ) {
        let layers = self
            .layers
            .get_or_insert_with(|| make(renderer, folder, weather));
        let (heavens, air) = (sky.heavens(), sky.air());
        let body = if heavens.sun.y >= 0.0 {
            heavens.sun
        } else {
            heavens.moon
        };
        self.seen.clear();
        for of in seen {
            let Some(Some(layer)) = layers.get_mut(of.number) else {
                continue;
            };
            let [east, north] = self.travel.of(of.number);
            let spin = f64::from(of.layer.voxel_spin_rate).to_radians() * self.turning;
            let look = CloudLook {
                place: DVec3::new(east, f64::from(of.base), north),
                thickness: of.layer.thickness,
                density: of.layer.density,
                alpha: of.layer.alpha * of.fade,
                towards: body.as_vec3(),
                light: air.on_clouds().as_vec3().to_array(),
                ambient: Vec3::splat(air.ambient() as f32).to_array(),
                spin: (spin % std::f64::consts::TAU) as f32,
            };
            layer.update(renderer, &look, eye);
            self.seen.push(of.number);
        }
    }

    /// The layers seen, the farthest first.
    pub fn seen(&self) -> Vec<&CloudLayer> {
        let layers = self.layers.as_deref().unwrap_or_default();
        self.seen
            .iter()
            .filter_map(|number| layers.get(*number)?.as_ref())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_wind_at_its_height_leans_a_cloud() {
        let kind = SilverLiningType {
            wind_direction: std::f32::consts::FRAC_PI_2,
            wind_speed: 10.0,
            wind_altitude: [0.0, 3000.0],
            ..Default::default()
        };
        assert!(lean(&kind, 2000.0).abs_diff_eq(DVec2::new(10.0, 0.0), 1e-5));
        assert_eq!(lean(&kind, 3000.0), DVec2::ZERO);
    }
}

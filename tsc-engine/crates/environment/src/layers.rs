//! The cloud layers of a SilverLining weather: which are seen, how high they are, what they close
//! the sky with, and where the wind has carried them (spec: silverlining.md, silverlining-clouds.md).

use atmosphere::Overcast;
use saves::Archive;
use world::{CloudLayer, CloudType, SilverLiningTransition, SilverLiningType, SilverLiningWeather};

use crate::Conditions;
use crate::weather::progress;

/// A layer as it is now.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SeenLayer<'a> {
    /// Which of the weather's layers it is, those of all types counted in the file's order.
    pub number: usize,
    pub layer: &'a CloudLayer,
    /// How far it has faded in, 0 to 1.
    pub fade: f32,
    /// How high its base is in the world, metres.
    pub base: f32,
}

/// The type that goes, the one that comes, and how far it has come.
pub(crate) struct Change<'a> {
    pub from: &'a SilverLiningType,
    pub to: &'a SilverLiningType,
    pub weight: f32,
}

impl<'a> Change<'a> {
    /// That of `weather`, `passed` minutes after its start. `None` if it has no types.
    pub fn of(weather: &'a SilverLiningWeather, passed: f32) -> Option<Self> {
        let named = |name: &str| weather.types.iter().find(|kind| kind.name == name);
        let mut changes: Vec<(&SilverLiningTransition, _)> = weather
            .transitions
            .iter()
            .filter(|change| passed > change.time)
            .filter_map(|change| Some((change, named(&change.name)?)))
            .collect();
        changes.sort_by(|a, b| a.0.time.total_cmp(&b.0.time));
        let first = weather.types.first()?;
        Some(match changes.as_slice() {
            [] => Self {
                from: first,
                to: first,
                weight: 1.0,
            },
            [rest @ .., (change, to)] => Self {
                from: rest.last().map_or(first, |(_, kind)| kind),
                to,
                weight: progress(passed - change.time, change.duration),
            },
        })
    }

    /// The layers seen from `camera` metres up, the farthest first.
    pub fn layers(&self, weather: &'a SilverLiningWeather, camera: f32) -> Vec<SeenLayer<'a>> {
        let fade = |kind: &SilverLiningType| {
            let old = if kind.name == self.from.name {
                1.0 - self.weight
            } else {
                0.0
            };
            let new = if kind.name == self.to.name {
                self.weight
            } else {
                0.0
            };
            old + new
        };
        let mut layers: Vec<_> = weather
            .types
            .iter()
            .flat_map(|kind| kind.layers.iter().map(move |layer| (layer, fade(kind))))
            .enumerate()
            .filter(|(_, (_, fade))| *fade > 0.0)
            .map(|(number, (layer, fade))| SeenLayer {
                number,
                layer,
                fade,
                base: base(layer, camera),
            })
            .collect();
        // Those equally far keep the file's order.
        let distance = |seen: &SeenLayer| {
            let below = camera - seen.base;
            below.abs().min((below - seen.layer.thickness).abs())
        };
        layers.sort_by(|a, b| distance(b).total_cmp(&distance(a)));
        layers
    }
}

/// How high the base of `layer` is, seen from `camera` metres up. Most stay as far above it.
fn base(layer: &CloudLayer, camera: f32) -> f32 {
    if layer.relative_to_camera_altitude {
        camera + layer.base_altitude
    } else {
        layer.base_altitude
    }
}

/// Whether the camera is where a layer of `kind` can let something fall: under the base of a
/// stratus layer, or the top of another.
pub(crate) fn under_a_layer(kind: &SilverLiningType, camera: f32) -> bool {
    kind.layers.iter().any(|layer| {
        let above = match layer.cloud_type {
            CloudType::Stratus => 0.0,
            _ => layer.thickness,
        };
        camera < base(layer, camera) + above
    })
}

/// How the stratus among `layers` closes the sky over a camera at this height.
pub fn overcast(layers: &[SeenLayer], camera: f32) -> Overcast {
    /// `stratus-overcast-threshold`, and how much of the light comes through at full density.
    const THRESHOLD: f32 = 0.5;
    const AMBIENT: f64 = 0.2;
    const DIRECT: f64 = 0.1;
    layers
        .iter()
        .filter(|seen| seen.layer.cloud_type == CloudType::Stratus)
        .filter(|seen| seen.layer.density > THRESHOLD)
        .map(|seen| {
            let density = seen.layer.density.min(1.0);
            let left = seen.base + seen.layer.thickness - camera;
            let under = (left / seen.layer.thickness.max(1.0)).clamp(0.0, 1.0);
            let density_wide = f64::from(density);
            Overcast {
                amount: f64::from(under * seen.fade) * density_wide,
                ambient: density_wide * AMBIENT,
                direct: density_wide * DIRECT,
            }
        })
        .max_by(|a, b| a.amount.total_cmp(&b.amount))
        .unwrap_or_default()
}

/// How far the wind has carried each layer, metres east and north.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CloudTravel {
    gone: Vec<[f64; 2]>,
}

impl CloudTravel {
    /// Lets `seconds` pass. The wind comes from its direction, a compass bearing, and blows on the
    /// layers whose base is in its range of heights.
    pub fn advance(&mut self, seconds: f32, conditions: &Conditions, layers: &[SeenLayer]) {
        let (sine, cosine) = conditions.wind_direction.sin_cos();
        let way = f64::from(conditions.wind_speed * seconds);
        let [low, high] = conditions.wind_heights;
        for seen in layers.iter().filter(|seen| moves(seen.layer)) {
            if !(low..high).contains(&seen.base) {
                continue;
            }
            if self.gone.len() <= seen.number {
                self.gone.resize(seen.number + 1, [0.0; 2]);
            }
            let [east, north] = &mut self.gone[seen.number];
            *east -= way * f64::from(sine);
            *north -= way * f64::from(cosine);
        }
    }

    /// How far layer `number` has come.
    pub fn of(&self, number: usize) -> [f64; 2] {
        self.gone.get(number).copied().unwrap_or_default()
    }

    pub fn keep(&mut self, archive: &mut Archive) {
        archive.list(
            "layer",
            &mut self.gone,
            Default::default,
            |archive, gone| {
                archive.value("east", &mut gone[0]);
                archive.value("north", &mut gone[1]);
            },
        );
        for part in self.gone.iter_mut().flatten() {
            if !part.is_finite() {
                *part = 0.0;
            }
        }
    }
}

/// The library draws endless cirrus and cirrocumulus without moving them.
fn moves(layer: &CloudLayer) -> bool {
    let still = [CloudType::Cirrocumulus, CloudType::CirrusFibratus];
    !(layer.infinite && still.contains(&layer.cloud_type))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layer(cloud_type: CloudType, density: f32) -> CloudLayer {
        CloudLayer {
            infinite: true,
            relative_to_camera_altitude: true,
            base_altitude: 2000.0,
            thickness: 200.0,
            density,
            cloud_type,
            ..CloudLayer::default()
        }
    }

    fn seen(layer: &CloudLayer, fade: f32, camera: f32) -> SeenLayer<'_> {
        SeenLayer {
            number: 0,
            layer,
            fade,
            base: base(layer, camera),
        }
    }

    #[test]
    fn a_layer_stays_above_the_camera() {
        let mut stratus = layer(CloudType::Stratus, 0.9);
        assert_eq!(base(&stratus, 3000.0), 5000.0);
        let kind = SilverLiningType {
            layers: vec![stratus.clone()],
            ..Default::default()
        };
        assert!(under_a_layer(&kind, 3000.0));
        stratus.relative_to_camera_altitude = false;
        assert_eq!(base(&stratus, 3000.0), 2000.0);
    }

    #[test]
    fn thick_stratus_closes_the_sky() {
        let stratus = layer(CloudType::Stratus, 0.9);
        let over = overcast(&[seen(&stratus, 1.0, 0.0)], 0.0);
        let near = |a: f64, b: f64| (a - b).abs() < 1e-6;
        assert!(near(over.amount, 0.9) && near(over.ambient, 0.18) && near(over.direct, 0.09));
        assert!(near(
            overcast(&[seen(&stratus, 0.5, 0.0)], 0.0).amount,
            0.45
        ));
        // Not thin stratus, nor other clouds, nor from above.
        let thin = layer(CloudType::Stratus, 0.5);
        let cumulus = layer(CloudType::CumulusCongestus, 1.0);
        let both = [seen(&thin, 1.0, 0.0), seen(&cumulus, 1.0, 0.0)];
        assert_eq!(overcast(&both, 0.0), Overcast::default());
        let fixed = CloudLayer {
            relative_to_camera_altitude: false,
            ..stratus
        };
        assert_eq!(overcast(&[seen(&fixed, 1.0, 0.0)], 2200.0).amount, 0.0);
    }

    #[test]
    fn clouds_go_where_the_wind_blows_to() {
        let conditions = Conditions {
            wind_direction: 67.0_f32.to_radians(),
            wind_speed: 25.0,
            wind_heights: [0.0, 5000.0],
            ..Default::default()
        };
        let cumulus = layer(CloudType::CumulusCongestus, 1.0);
        let mut travel = CloudTravel::default();
        travel.advance(1.0, &conditions, &[seen(&cumulus, 1.0, 0.0)]);
        // What the game's own code gives.
        let [east, north] = travel.of(0);
        assert!((east + 23.01).abs() < 0.01 && (north + 9.77).abs() < 0.01);
        // Above the wind it stays, and endless cirrus always does.
        let before = travel.clone();
        travel.advance(1.0, &conditions, &[seen(&cumulus, 1.0, 3500.0)]);
        let cirrus = layer(CloudType::CirrusFibratus, 1.0);
        travel.advance(1.0, &conditions, &[seen(&cirrus, 1.0, 0.0)]);
        assert_eq!(travel, before);
        let mut again = CloudTravel::default();
        let (saved, read) = saves::transfer(&mut travel, &mut again, CloudTravel::keep);
        assert_eq!((saved, &travel), (read, &again));
    }
}

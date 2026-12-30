//! SilverLining cloud layers of a weather blueprint (spec: `tsc-spec/specs/silverlining.md`).

use crate::view::View;
use crate::weather::{PRECIPITATION_RAIN, PRECIPITATION_SLEET, PRECIPITATION_SNOW, is_true};

/// `cSLCloudLayer::kCloudType`, in the file's enum order (the game's own table, 0x1816214c8).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CloudType {
    Cirrocumulus,
    CirrusFibratus,
    #[default]
    Stratus,
    CumulusMediocris,
    CumulusCongestus,
    CumulonimbusCappilatus,
    Stratocumulus,
}

impl CloudType {
    /// An unknown name is read as the default, as the enum reader of the original does not
    /// report it (Q101).
    fn from_name(name: &str) -> Self {
        match name {
            "eCirrocumulus" => Self::Cirrocumulus,
            "eCirrusFibratus" => Self::CirrusFibratus,
            "eCumulusMediocris" => Self::CumulusMediocris,
            "eCumulusCongestus" => Self::CumulusCongestus,
            "eCumulonimbusCappilatus" => Self::CumulonimbusCappilatus,
            "eStratocumulus" => Self::Stratocumulus,
            _ => Self::Stratus,
        }
    }

    /// The library's cloud type number the game's table (0x181658278) maps this one to.
    pub fn library_number(self) -> u32 {
        [0, 2, 3, 4, 5, 7, 8][self as usize]
    }
}

/// `cSLCloudLayer`: one layer of a weather type. Only what the game hands the library.
#[derive(Debug, Clone, PartialEq)]
pub struct CloudLayer {
    /// A layer that covers the whole sky; the others are boxes at `longitude`, `latitude`.
    pub infinite: bool,
    pub longitude: f32,
    pub latitude: f32,
    /// Metres.
    pub base_altitude: f32,
    pub base_width: f32,
    pub base_length: f32,
    pub relative_to_camera_altitude: bool,
    pub thickness: f32,
    pub density: f32,
    pub alpha: f32,
    pub cloud_type: CloudType,
    pub voxel_spin_rate: f32,
    pub enable_growth: bool,
    pub initial_growth_iterations: i32,
    /// `None` for `eNone`; otherwise `PRECIPITATION_*` as the weather controller numbers them.
    pub precipitation: Option<i32>,
    /// Per hour as the files have it; 30 is the heaviest the game tells apart.
    pub precipitation_rate: f32,
}

impl CloudLayer {
    pub(crate) fn read(layer: View) -> Self {
        let number = |field| layer.find_f32(field).unwrap_or_default();
        Self {
            infinite: is_true(layer, "IsInfinite"),
            longitude: number("Longitude"),
            latitude: number("Latitude"),
            base_altitude: number("BaseAltitude"),
            base_width: number("BaseWidth"),
            base_length: number("BaseLength"),
            relative_to_camera_altitude: is_true(layer, "RelativeToCameraAltitude"),
            thickness: number("Thickness"),
            density: number("Density"),
            alpha: number("Alpha"),
            cloud_type: CloudType::from_name(layer.find_text("CloudType").unwrap_or_default()),
            voxel_spin_rate: number("VoxelSpinRate"),
            enable_growth: layer.flag("EnableGrowth"),
            initial_growth_iterations: layer.find_i32("InitialGrowthIterations").unwrap_or(0),
            precipitation: match layer.find_text("PrecipitationType") {
                Some("eRain") => Some(PRECIPITATION_RAIN),
                Some("eDrySnow" | "eWetSnow") => Some(PRECIPITATION_SNOW),
                Some("eSleet") => Some(PRECIPITATION_SLEET),
                _ => None,
            },
            precipitation_rate: number("PrecipitationRate"),
        }
    }
}

/// What a weather type lets fall, as `cSilverLiningWeather::SetWeatherType` works it out:
/// the type and the strength (0 to 1) it ramps towards.
///
/// A layer replaces the best so far when it is stronger, or when it is rain and the best so far is
/// not (the original's test, so a weak rain layer beats a strong snow layer that came before it).
pub fn precipitation_target(layers: &[CloudLayer]) -> (i32, f32) {
    let (mut kind, mut strength) = (PRECIPITATION_RAIN, 0.0_f32);
    for layer in layers {
        let Some(layer_kind) = layer.precipitation else {
            continue;
        };
        let layer_strength = (layer.precipitation_rate / 30.0).clamp(0.0, 1.0);
        let rain = layer_kind == PRECIPITATION_RAIN;
        if layer_strength > strength || (kind != PRECIPITATION_RAIN && rain) {
            strength = layer_strength;
            kind = layer_kind;
        }
    }
    (kind, strength)
}

/// The rain the library makes its fog from, mm an hour. A later layer's replaces an earlier one's.
pub fn rain_rate(layers: &[CloudLayer]) -> f32 {
    layers
        .iter()
        .rfind(|layer| layer.precipitation == Some(PRECIPITATION_RAIN))
        .map_or(0.0, |layer| layer.precipitation_rate)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layer(precipitation: Option<i32>, rate: f32) -> CloudLayer {
        CloudLayer {
            infinite: true,
            longitude: 0.0,
            latitude: 0.0,
            base_altitude: 2000.0,
            base_width: 0.0,
            base_length: 0.0,
            relative_to_camera_altitude: false,
            thickness: 0.0,
            density: 1.0,
            alpha: 1.0,
            cloud_type: CloudType::Stratus,
            voxel_spin_rate: 0.0,
            enable_growth: false,
            initial_growth_iterations: 0,
            precipitation,
            precipitation_rate: rate,
        }
    }

    #[test]
    fn the_strongest_layer_wins() {
        let layers = [
            layer(Some(PRECIPITATION_RAIN), 6.0),
            layer(Some(PRECIPITATION_SNOW), 45.0),
            layer(None, 90.0),
        ];
        assert_eq!(precipitation_target(&layers), (PRECIPITATION_SNOW, 1.0));
    }

    #[test]
    fn a_later_rain_layer_beats_snow_whatever_its_strength() {
        let layers = [
            layer(Some(PRECIPITATION_SNOW), 30.0),
            layer(Some(PRECIPITATION_RAIN), 3.0),
        ];
        assert_eq!(precipitation_target(&layers), (PRECIPITATION_RAIN, 0.1));
        // The other way round, the snow is stronger and stays.
        let layers = [
            layer(layers[1].precipitation, 3.0),
            layer(layers[0].precipitation, 30.0),
        ];
        assert_eq!(precipitation_target(&layers), (PRECIPITATION_SNOW, 1.0));
    }

    #[test]
    fn only_rain_makes_the_rain_rate() {
        let layers = [
            layer(Some(PRECIPITATION_RAIN), 6.0),
            layer(Some(PRECIPITATION_RAIN), 15.0),
            layer(Some(PRECIPITATION_SNOW), 45.0),
        ];
        assert_eq!(rain_rate(&layers), 15.0);
        assert_eq!(rain_rate(&layers[2..]), 0.0);
    }

    #[test]
    fn nothing_falls_without_a_rate() {
        assert_eq!(
            precipitation_target(&[layer(Some(PRECIPITATION_RAIN), 0.0)]).1,
            0.0
        );
        assert_eq!(precipitation_target(&[]), (PRECIPITATION_RAIN, 0.0));
    }

    #[test]
    fn cloud_types_map_to_the_games_table() {
        assert_eq!(CloudType::from_name("eCirrocumulus").library_number(), 0);
        assert_eq!(CloudType::from_name("eStratus").library_number(), 3);
        assert_eq!(CloudType::from_name("eStratocumulus").library_number(), 8);
    }
}

//! Weather blueprints (spec: `tsc-spec/specs/environment.md`).

use crate::Error;
use crate::particle_look::{ParticleLook, read_look};
use crate::silver::{CloudLayer, precipitation_target};
use crate::sky::{Rgb, read_colour};
use crate::view::{View, read};

/// `Weather_Type` numbers.
pub const CLEAR: usize = 0;
pub const OVERCAST: usize = 1;
pub const RAIN: usize = 2;
pub const STORM: usize = 3;

/// Precipitation type numbers, as `GetCurrentPrecipitationType` gives them.
pub const PRECIPITATION_RAIN: i32 = 0;
pub const PRECIPITATION_SLEET: i32 = 1;
pub const PRECIPITATION_HAIL: i32 = 2;
pub const PRECIPITATION_SNOW: i32 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Fog {
    pub colour: Rgb,
    /// Metres.
    pub start: f32,
    pub end: f32,
}

/// One state of the weather.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct WeatherType {
    /// Radians.
    pub wind_direction: f32,
    pub wind_speed: f32,
    pub precipitation_type: i32,
    pub precipitation_density: f32,
    pub precipitation_speed: f32,
    /// `None` to keep the sky's fog.
    pub fog: Option<Fog>,
    /// How long it takes to come in, in minutes.
    pub blend_in: f32,
    /// How many more drops land on the windows, as a share of the most there can be. Only the
    /// weathers of an extension have it.
    pub glass_boost: f32,
    /// How much the clouds darken the light, 0 to 1.
    pub darkening: f32,
    /// How solid the wispy, thick and storm cloud layers of the sky are, 0 to 1.
    pub cloud_alphas: [f32; 3],
}

/// One entry of the weather's timetable.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WeatherEvent {
    /// [`CLEAR`] to [`STORM`].
    pub weather: usize,
    pub minutes: f32,
}

/// `cWeatherPatternBP`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct WeatherPattern {
    /// Clear, overcast, rain and storm.
    pub types: [WeatherType; 4],
    pub events: Vec<WeatherEvent>,
    /// The particles, by `PRECIPITATION_*` number.
    pub looks: Box<[ParticleLook; 4]>,
}

/// One weather of a SilverLining blueprint.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SilverLiningType {
    pub name: String,
    /// Radians (the file has degrees).
    pub wind_direction: f32,
    pub wind_speed: f32,
    /// Of the cloud layer that lets most fall; 0 if none does.
    pub precipitation_density: f32,
    pub precipitation_type: i32,
    /// The layers the library is given, in file order.
    pub layers: Vec<crate::silver::CloudLayer>,
    /// Metres; the wind blows between these altitudes.
    pub wind_altitude: [f32; 2],
    pub crepuscular_effect: f32,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct SilverLiningTransition {
    pub name: String,
    /// Minutes after the start.
    pub time: f32,
    pub duration: f32,
}

/// `cSilverLiningWeatherBlueprint`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SilverLiningWeather {
    pub types: Vec<SilverLiningType>,
    pub transitions: Vec<SilverLiningTransition>,
    /// Such as `eWeatherTypeRain`.
    pub archetype: String,
    /// `FogColour` and `FogEnd` when `FogOverrideEnabled` (spec: silverlining, Fog).
    pub fog_override: Option<(Rgb, f32)>,
    pub terrain_shadows: bool,
    /// `(GMTOffset, DSTOffset)` hours when `TimeZoneOverrideEnabled`.
    pub time_zone: Option<(f32, f32)>,
    pub audio_control: Option<String>,
    pub near_clip_adjustment: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub enum WeatherBlueprint {
    Pattern(WeatherPattern),
    SilverLining(SilverLiningWeather),
}

impl Default for WeatherBlueprint {
    fn default() -> Self {
        Self::Pattern(WeatherPattern::default())
    }
}

/// What a chain does when it has run out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LoopMode {
    #[default]
    Restart,
    HoldEnd,
    Stop,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct EventChain {
    pub name: String,
    /// Minutes.
    pub blend_out: f32,
    pub loop_mode: LoopMode,
    /// The names of the weathers and how many minutes each lasts.
    pub events: Vec<(String, f32)>,
    /// When the last local event is over, in minutes from the start.
    pub locations_end: f32,
}

/// `cWeatherPatternExtensionBlueprint`: the chains scripts can start.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct WeatherExtension {
    /// By name. Their precipitation type is not used.
    pub weathers: Vec<(String, WeatherType)>,
    pub chains: Vec<EventChain>,
}

impl WeatherBlueprint {
    pub fn read(bytes: &[u8]) -> Result<Self, Error> {
        read(bytes, |root| {
            let weather = root.expect("cBlueprintLoader")?.object("Blueprint")?;
            match weather.class() {
                "cWeatherPatternBP" => Ok(Self::Pattern(read_pattern(weather)?)),
                "cSilverLiningWeatherBlueprint" => Ok(Self::SilverLining(read_silver(weather))),
                other => Err(Error::WrongRoot(other.to_owned())),
            }
        })
    }
}

pub(crate) fn is_true(object: View, field: &str) -> bool {
    object.find_text(field) == Some("eTrue") || object.flag(field)
}

/// The number at the end of a name such as `eWeatherTypeRain`.
fn type_number(name: &str) -> usize {
    ["Clear", "Overcast", "Rain", "Storm"]
        .iter()
        .position(|kind| name.ends_with(kind))
        .unwrap_or(CLEAR)
}

fn read_type(object: View) -> Result<WeatherType, Error> {
    let number = |field| object.find_f32(field).unwrap_or_default();
    let fog = is_true(object, "FogOverride")
        .then(|| {
            Ok::<_, Error>(Fog {
                colour: read_colour(object, "FogColour")?,
                start: object.f32("FogStart")?,
                end: object.f32("FogEnd")?,
            })
        })
        .transpose()?;
    let precipitation_type = match object.find_text("PrecipitationType") {
        Some("ePrecipitationSleet") => PRECIPITATION_SLEET,
        Some("ePrecipitationHail") => PRECIPITATION_HAIL,
        Some("ePrecipitationSnow") => PRECIPITATION_SNOW,
        _ => PRECIPITATION_RAIN,
    };
    Ok(WeatherType {
        wind_direction: number("WindDirection"),
        wind_speed: number("WindSpeed"),
        precipitation_type,
        precipitation_density: number("PrecipitationDensity"),
        precipitation_speed: number("PrecipitationSpeed"),
        fog,
        blend_in: number("BlendInTime"),
        glass_boost: number("GlassWeatherEffectBoost"),
        darkening: 0.0,
        cloud_alphas: [0.0; 3],
    })
}

/// The darkening and layer alphas of a `cCloudDescription`, which may be in a field of an entry.
fn read_clouds(cloud: View) -> (f32, [f32; 3]) {
    let number = |field| {
        cloud
            .find_f32(field)
            .or_else(|| cloud.find("CloudDescription")?.find_f32(field))
            .unwrap_or_default()
    };
    let layers = ["WispyLayerAlpha", "ThickCloudLayerAlpha", "StormLayerAlpha"];
    (number("ColourDarkeningIntensity"), layers.map(number))
}

fn read_pattern(pattern: View) -> Result<WeatherPattern, Error> {
    let mut types = [WeatherType::default(); 4];
    let fields = [
        ("WeatherTypeClear", "CloudClear"),
        ("WeatherTypeOvercast", "CloudOvercast"),
        ("WeatherTypeRain", "CloudRain"),
        ("WeatherTypeStorm", "CloudStorm"),
    ];
    for (kind, (weather, cloud)) in types.iter_mut().zip(fields) {
        *kind = read_type(pattern.object(weather)?)?;
        let clouds = pattern.find(cloud).map(read_clouds).unwrap_or_default();
        (kind.darkening, kind.cloud_alphas) = clouds;
    }
    let events = pattern
        .objects("WeatherEvent")
        .map(|event| WeatherEvent {
            weather: type_number(event.find_text("Type").unwrap_or_default()),
            minutes: event.find_f32("Time").unwrap_or_default(),
        })
        .collect();
    let looks = [
        "PrecipitationRain",
        "PrecipitationSleet",
        "PrecipitationHail",
        "PrecipitationSnow",
    ]
    .map(|field| pattern.find(field).map(read_look).unwrap_or_default());
    let looks = Box::new(looks);
    Ok(WeatherPattern {
        types,
        events,
        looks,
    })
}

fn read_silver(weather: View) -> SilverLiningWeather {
    let text = |object: View, field| object.find_text(field).unwrap_or_default().to_owned();
    let types = weather
        .objects("WeatherType")
        .map(|kind| {
            let mut read = SilverLiningType {
                name: text(kind, "TypeName"),
                wind_direction: kind
                    .find_f32("WindDirection")
                    .unwrap_or_default()
                    .to_radians(),
                wind_speed: kind.find_f32("WindSpeed").unwrap_or_default(),
                ..Default::default()
            };
            read.layers = kind.objects("CloudLayer").map(CloudLayer::read).collect();
            let (type_, density) = precipitation_target(&read.layers);
            read.precipitation_type = type_;
            read.precipitation_density = density;
            read.wind_altitude = [
                kind.find_f32("WindMinAltitude").unwrap_or_default(),
                kind.find_f32("WindMaxAltitude").unwrap_or_default(),
            ];
            read.crepuscular_effect = kind.find_f32("CrepuscularEffect").unwrap_or_default();
            read
        })
        .collect();
    let transitions = weather
        .objects("WeatherTransition")
        .map(|change| SilverLiningTransition {
            name: text(change, "TypeName"),
            time: change.find_f32("Time").unwrap_or_default(),
            duration: change.find_f32("TransitionTime").unwrap_or_default(),
        })
        .collect();
    SilverLiningWeather {
        types,
        transitions,
        archetype: text(weather, "WeatherArchetype"),
        fog_override: is_true(weather, "FogOverrideEnabled").then(|| {
            let colour = weather
                .find("FogColour")
                .and_then(|_| read_colour(weather, "FogColour").ok())
                .unwrap_or_default();
            (colour, weather.find_f32("FogEnd").unwrap_or_default())
        }),
        terrain_shadows: is_true(weather, "TerrainShadows"),
        time_zone: is_true(weather, "TimeZoneOverrideEnabled").then(|| {
            (
                weather.find_f32("GMTOffset").unwrap_or_default(),
                weather.find_f32("DSTOffset").unwrap_or_default(),
            )
        }),
        audio_control: is_true(weather, "AudioControlOverrideEnabled")
            .then(|| text(weather, "AudioControl")),
        near_clip_adjustment: weather.find_f32("NearClipAdjustment").unwrap_or_default(),
    }
}

impl WeatherExtension {
    pub fn read(bytes: &[u8]) -> Result<Self, Error> {
        read(bytes, |root| {
            let extension = root.expect("cBlueprintLoader")?.object("Blueprint")?;
            let text = |object: View, field| object.find_text(field).unwrap_or_default().to_owned();
            let clouds: Vec<_> = extension
                .objects("CloudDescription")
                .map(|cloud| (text(cloud, "Name"), read_clouds(cloud)))
                .collect();
            let weathers = extension
                .objects("Weather")
                .map(|weather| {
                    let mut kind = read_type(weather)?;
                    let cloud = weather.find_text("CloudDescription");
                    let found = clouds.iter().find(|(name, _)| Some(name.as_str()) == cloud);
                    (kind.darkening, kind.cloud_alphas) =
                        found.map(|(_, read)| *read).unwrap_or_default();
                    Ok((text(weather, "Name"), kind))
                })
                .collect::<Result<_, Error>>()?;
            let chains = extension
                .objects("TriggeredWeatherEventChain")
                .map(|chain| {
                    let number = |object: View, field| object.find_f32(field).unwrap_or_default();
                    EventChain {
                        name: text(chain, "Name"),
                        blend_out: number(chain, "BlendOutTime"),
                        loop_mode: match chain.find_text("LoopMode") {
                            Some("eHoldEnd") => LoopMode::HoldEnd,
                            Some("eStop") => LoopMode::Stop,
                            _ => LoopMode::Restart,
                        },
                        events: chain
                            .objects("TimedWeatherEvent")
                            .map(|event| (text(event, "WeatherType"), number(event, "Duration")))
                            .collect(),
                        locations_end: chain
                            .objects("LocationEvent")
                            .map(|event| number(event, "Delay") + number(event, "Duration"))
                            .fold(0.0, f32::max),
                    }
                })
                .collect();
            Ok(Self { weathers, chains })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blueprint(object: &str) -> String {
        format!(
            "<cBlueprintLoader xmlns:d=\"http://www.kuju.com/TnT/2003/Delta\"><Blueprint>{object}</Blueprint></cBlueprintLoader>"
        )
    }

    #[test]
    fn reads_a_pattern() {
        let kind = |name: &str, fog: &str| {
            format!(
                "<{name}><cWeatherType><PrecipitationType>ePrecipitationSnow</PrecipitationType>\
                 <FogOverride>{fog}</FogOverride><FogColour><cHcColour><Red d:type=\"sFloat32\">1</Red>\
                 <Green d:type=\"sFloat32\">0</Green><Blue d:type=\"sFloat32\">0</Blue></cHcColour></FogColour><FogStart d:type=\"sFloat32\">2</FogStart>\
                 <FogEnd d:type=\"sFloat32\">3</FogEnd><BlendInTime d:type=\"sFloat32\">4</BlendInTime></cWeatherType></{name}>"
            )
        };
        let text = blueprint(&format!(
            "<cWeatherPatternBP>{}{}{}{}<CloudRain><cCloudDescription>\
             <ColourDarkeningIntensity d:type=\"sFloat32\">0.5</ColourDarkeningIntensity>\
             <ThickCloudLayerAlpha d:type=\"sFloat32\">0.75</ThickCloudLayerAlpha></cCloudDescription>\
             </CloudRain><WeatherEvent><cWeatherEvent><Type>eWeatherTypeRain</Type><Time d:type=\"sFloat32\">5</Time>\
             </cWeatherEvent></WeatherEvent><PrecipitationSnow><cPrecipitationDescription>\
             <TopRightViewSpaceOffset><cRVector2><X d:type=\"sFloat32\">0.5</X><Y d:type=\"sFloat32\">2</Y>\
             </cRVector2></TopRightViewSpaceOffset><AlphaTop d:type=\"sUInt32\">255</AlphaTop>\
             <ParticleStreakMultiplier d:type=\"sFloat32\">3</ParticleStreakMultiplier>\
             <TextureID d:type=\"cDeltaString\">A\\B\\[00]flake</TextureID></cPrecipitationDescription>\
             </PrecipitationSnow></cWeatherPatternBP>",
            kind("WeatherTypeClear", "eFalse"),
            kind("WeatherTypeOvercast", "eTrue"),
            kind("WeatherTypeRain", "eTrue"),
            kind("WeatherTypeStorm", "eFalse"),
        ));
        let Ok(WeatherBlueprint::Pattern(pattern)) = WeatherBlueprint::read(text.as_bytes()) else {
            panic!("not a pattern");
        };
        let snow = &pattern.looks[PRECIPITATION_SNOW as usize];
        assert_eq!(snow.offset, [0.0, 0.0, 0.5, 2.0]);
        assert_eq!((snow.alpha, snow.streak), ([1.0, 0.0], 3.0));
        assert!(snow.texture.ends_with("[00]flake"));
        assert_eq!(
            pattern.looks[PRECIPITATION_RAIN as usize],
            ParticleLook::default()
        );
        assert_eq!(pattern.types[CLEAR].fog, None);
        assert_eq!(pattern.types[RAIN].fog.map(|fog| fog.end), Some(3.0));
        assert_eq!(pattern.types[RAIN].darkening, 0.5);
        assert_eq!(pattern.types[RAIN].cloud_alphas, [0.0, 0.75, 0.0]);
        assert_eq!(pattern.types[RAIN].precipitation_type, PRECIPITATION_SNOW);
        assert_eq!(
            pattern.events,
            [WeatherEvent {
                weather: RAIN,
                minutes: 5.0
            }]
        );
    }

    #[test]
    fn takes_the_strongest_cloud_layer() {
        let layer = |kind: &str, rate: f32| {
            format!(
                "<cSLCloudLayer><PrecipitationType>{kind}</PrecipitationType>\
                 <PrecipitationRate d:type=\"sFloat32\">{rate}</PrecipitationRate></cSLCloudLayer>"
            )
        };
        let text = blueprint(&format!(
            "<cSilverLiningWeatherBlueprint><WeatherType><cSilverLiningWeatherType>\
             <CloudLayer>{}{}{}</CloudLayer></cSilverLiningWeatherType></WeatherType>\
             <WeatherArchetype>eWeatherTypeRain</WeatherArchetype></cSilverLiningWeatherBlueprint>",
            layer("eRain", 6.0),
            layer("eDrySnow", 45.0),
            layer("eNone", 90.0),
        ));
        let Ok(WeatherBlueprint::SilverLining(weather)) = WeatherBlueprint::read(text.as_bytes())
        else {
            panic!("not SilverLining");
        };
        assert_eq!(weather.types[0].precipitation_density, 1.0);
        assert_eq!(weather.types[0].precipitation_type, PRECIPITATION_SNOW);
    }
}

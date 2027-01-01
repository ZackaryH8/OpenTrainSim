//! The weather as time goes by (rules 9–25).

use std::f32::consts::{PI, TAU};

use saves::Archive;
use world::{
    CLEAR, EventChain, Fog, LoopMode, PRECIPITATION_RAIN, PRECIPITATION_SLEET, PRECIPITATION_SNOW,
    STORM, SilverLiningType, SilverLiningWeather, WeatherBlueprint, WeatherExtension,
    WeatherPattern, WeatherType,
};

use crate::layers::{Change, SeenLayer, under_a_layer};
use crate::{DAY, Look, TurnRate, mix, mix3};

/// The weather at one moment.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Conditions {
    /// `Weather_Type`: clear, overcast, rain or storm.
    pub weather_type: usize,
    pub precipitation_type: i32,
    pub precipitation_density: f32,
    pub precipitation_speed: f32,
    /// How many more drops land on the windows of a cab, as a share of the most there can be.
    pub glass_boost: f32,
    /// A legacy weather's particles; `None` for a SilverLining weather, whose library has its own.
    pub look: Option<Look>,
    /// What the library lets fall. Nothing for a legacy weather.
    pub falls: Falls,
    pub wind_direction: f32,
    pub wind_speed: f32,
    /// Between which heights it blows on a SilverLining weather's clouds, metres.
    pub wind_heights: [f32; 2],
    /// How fast the wind turns the sky dome's cloud layers.
    pub cloud_turn: TurnRate,
    /// The clouds' `c`, 0 to 1.
    pub darkening: f32,
    /// Of the wispy, thick and storm cloud layers of the sky.
    pub cloud_alphas: [f32; 3],
    /// The SilverLining library draws this weather, so the game's own fog rules give way.
    pub silver_lining: bool,
    pub fog: Fog,
    /// The fog's colour is a SilverLining blueprint's own, to be multiplied by the ambient light.
    pub fog_takes_ambient: bool,
}

/// What the SilverLining library lets fall, mm an hour of each, at most [`Falls::HEAVIEST`].
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Falls {
    pub rain: f32,
    pub sleet: f32,
    pub snow: f32,
    /// The snow is wet: it weighs more and falls faster.
    pub wet_snow: bool,
}

/// Where a SilverLining weather's fog ends without an override, metres: hardly any haze.
const SILVER_LINING_FOG_END: f32 = 20_000.0;

impl Falls {
    /// The heaviest of each the library knows (`rain-max-intensity` and so on).
    pub const HEAVIEST: f32 = 30.0;

    /// What these cloud layers let fall, with how far each has faded in. Rain, sleet and snow fall
    /// together; of two layers with the same one, the later counts, which is the nearer: see `Change::layers`.
    fn of(layers: &[SeenLayer]) -> Self {
        let mut falls = Self::default();
        for SeenLayer { layer, fade, .. } in layers {
            let rate = (layer.precipitation_rate * fade).clamp(0.0, Self::HEAVIEST);
            match layer.precipitation {
                Some(PRECIPITATION_RAIN) => falls.rain = rate,
                Some(PRECIPITATION_SLEET) => falls.sleet = rate,
                Some(PRECIPITATION_SNOW) => {
                    falls.snow = rate;
                    falls.wet_snow = layer.wet_snow;
                }
                _ => {}
            }
        }
        falls
    }

    /// Where the library's fog ends in it, metres (spec: silverlining, Fog). It is made from how far
    /// one can see in each of them, and their thicknesses, one part per metre, add up.
    fn fog_end(&self) -> f32 {
        let fog = |visibility: f32| 3.91 / visibility / 1.3;
        let drops = |rate: f32| {
            if rate > 0.0 {
                fog(11_600.0 * rate.powf(-0.63))
            } else {
                0.0
            }
        };
        // What the flakes weigh, and how fast they fall, metres a second.
        let (weight, speed) = if self.wet_snow {
            (0.072, 2.0)
        } else {
            (0.017, 1.0)
        };
        let flakes = if self.snow > 0.0 {
            fog(1.3 * weight * speed * 36_000.0 / self.snow)
        } else {
            0.0
        };
        let thickness = drops(self.rain) + drops(self.sleet) + flakes;
        if thickness > 0.0 {
            (1.0 / thickness).clamp(1.0, SILVER_LINING_FOG_END)
        } else {
            SILVER_LINING_FOG_END
        }
    }
}

/// A chain a script has started.
#[derive(Debug, Default)]
struct Running {
    chain: usize,
    /// Time of day, seconds.
    start: f32,
    restarted: bool,
    /// Set when another chain was asked for: the minute from which it fades out.
    replaced: Option<f32>,
}

#[derive(Debug)]
pub struct WeatherController {
    weather: WeatherBlueprint,
    extension: WeatherExtension,
    /// Time of day at the start, seconds.
    start: f32,
    running: Option<Running>,
    wanted: Option<String>,
    /// SilverLining: the precipitation amount now, and the time of day it was last moved.
    ramp: f32,
    last_time: Option<f32>,
    /// How high the camera is, metres.
    camera: f32,
    /// The camera is where no rain or snow gets.
    sheltered: bool,
}

/// Minutes of time of day from `from` to `to`.
fn minutes(from: f32, to: f32) -> f32 {
    (to - from).rem_euclid(DAY) / 60.0
}

/// How far a blend that takes `duration` is after `passed`.
pub(crate) fn progress(passed: f32, duration: f32) -> f32 {
    if duration > 0.0 {
        (passed / duration).clamp(0.0, 1.0)
    } else {
        1.0
    }
}

/// The last of the items that have started by `now`, and when it did. The first starts at 0 and
/// each lasts as long as `duration` says.
fn current<T>(items: &[T], now: f32, duration: impl Fn(&T) -> f32) -> Option<(usize, f32)> {
    let mut start = 0.0;
    let mut found = None;
    for (index, item) in items.iter().enumerate() {
        if start > now {
            break;
        }
        found = Some((index, start));
        start += duration(item);
    }
    found
}

/// Rule 14, and the fog of rule 15.
fn blend(from: Conditions, to: Conditions, weight: f32) -> Conditions {
    let turn = (to.wind_direction - from.wind_direction + PI).rem_euclid(TAU) - PI;
    let number = |a, b| mix(a, b, weight);
    let later = weight >= 0.5;
    Conditions {
        weather_type: if later { to } else { from }.weather_type,
        precipitation_type: if later { to } else { from }.precipitation_type,
        precipitation_density: number(from.precipitation_density, to.precipitation_density),
        precipitation_speed: number(from.precipitation_speed, to.precipitation_speed),
        glass_boost: number(from.glass_boost, to.glass_boost),
        look: match (from.look, to.look) {
            (Some(from), Some(to)) => Some(from.blend(to, weight)),
            (from_look, to_look) => {
                if later {
                    to_look
                } else {
                    from_look
                }
            }
        },
        falls: if later { to } else { from }.falls,
        wind_direction: (from.wind_direction + turn * weight).rem_euclid(TAU),
        wind_speed: number(from.wind_speed, to.wind_speed),
        wind_heights: std::array::from_fn(|i| number(from.wind_heights[i], to.wind_heights[i])),
        cloud_turn: from.cloud_turn.blend(to.cloud_turn, weight),
        darkening: number(from.darkening, to.darkening),
        cloud_alphas: mix3(from.cloud_alphas, to.cloud_alphas, weight),
        silver_lining: if later { to } else { from }.silver_lining,
        fog: Fog {
            colour: mix3(from.fog.colour, to.fog.colour, weight),
            start: number(from.fog.start, to.fog.start),
            end: number(from.fog.end, to.fog.end),
        },
        fog_takes_ambient: if later { to } else { from }.fog_takes_ambient,
    }
}

fn state(kind: &WeatherType, weather_type: usize, sky_fog: Fog) -> Conditions {
    Conditions {
        weather_type,
        precipitation_type: kind.precipitation_type,
        precipitation_density: kind.precipitation_density,
        precipitation_speed: kind.precipitation_speed,
        glass_boost: kind.glass_boost,
        look: None,
        falls: Falls::default(),
        wind_direction: kind.wind_direction,
        wind_speed: kind.wind_speed,
        wind_heights: [0.0; 2],
        cloud_turn: TurnRate::legacy(kind.wind_speed),
        darkening: kind.darkening,
        cloud_alphas: kind.cloud_alphas,
        silver_lining: false,
        fog: kind.fog.unwrap_or(sky_fog),
        fog_takes_ambient: false,
    }
}

/// Rules 11 to 13.
fn legacy(pattern: &WeatherPattern, passed: f32, sky_fog: Fog) -> Conditions {
    let of = |weather: usize| {
        let weather = weather.min(STORM);
        let kind = &pattern.types[weather];
        Conditions {
            look: Some(Look::of(pattern, kind.precipitation_type)),
            ..state(kind, weather, sky_fog)
        }
    };
    let Some((index, start)) = current(&pattern.events, passed, |event| event.minutes) else {
        return of(CLEAR);
    };
    let weather = pattern.events[index].weather;
    let target = of(weather);
    let Some(before) = index.checked_sub(1) else {
        return target;
    };
    let blend_in = pattern.types[weather.min(STORM)].blend_in;
    let weight = progress(passed - start, blend_in);
    let mut blended = blend(of(pattern.events[before].weather), target, weight);
    blended.weather_type = weather;
    blended
}

/// Rules 24 and 25.
fn silver_lining(
    weather: &SilverLiningWeather,
    passed: f32,
    sky_fog: Fog,
    camera: f32,
) -> Conditions {
    let Some(change) = Change::of(weather, passed) else {
        return Conditions {
            darkening: 0.5,
            silver_lining: true,
            fog: Fog {
                end: SILVER_LINING_FOG_END,
                ..sky_fog
            },
            ..Conditions::default()
        };
    };
    // The sound's `Weather_Type` comes from the legacy pattern's event list, which a SilverLining
    // weather never runs: it stays clear, whatever the archetype (spec: environment, Q70).
    let weather_type = CLEAR;
    // The sky blueprint's fog is not used: without one of its own, the colour is the horizon's.
    let (colour, end) = weather
        .fog_override
        .unwrap_or((sky_fog.colour, SILVER_LINING_FOG_END));
    let of = |kind: &SilverLiningType| Conditions {
        weather_type,
        precipitation_type: kind.precipitation_type,
        precipitation_density: kind.precipitation_density,
        precipitation_speed: 1.0,
        glass_boost: 0.0,
        look: None,
        falls: Falls::default(),
        wind_direction: kind.wind_direction,
        wind_speed: kind.wind_speed,
        wind_heights: kind.wind_altitude,
        cloud_turn: TurnRate::default(),
        darkening: 0.5,
        cloud_alphas: [0.0; 3],
        silver_lining: true,
        fog: Fog {
            colour,
            start: 0.0,
            end,
        },
        fog_takes_ambient: weather.fog_override.is_some(),
    };
    let falls = Falls::of(&change.layers(weather, camera));
    let under = under_a_layer(change.to, camera);
    let to = of(change.to);
    let mut blended = blend(of(change.from), to, change.weight);
    // The new type's precipitation is the target from the moment it starts; the amount only
    // ramps towards it (in `WeatherController::update`), so it does not follow the blend.
    blended.precipitation_density = if under { to.precipitation_density } else { 0.0 };
    blended.precipitation_type = to.precipitation_type;
    if weather.fog_override.is_none() {
        blended.fog.end = falls.fog_end();
    }
    blended.falls = falls;
    blended
}

impl WeatherController {
    pub fn new(weather: WeatherBlueprint, extension: WeatherExtension, time: f32) -> Self {
        Self {
            weather,
            extension,
            start: time,
            running: None,
            wanted: None,
            ramp: 0.0,
            last_time: None,
            camera: 0.0,
            sheltered: false,
        }
    }

    /// Tells how high the camera is, metres, as SilverLining's layers are at heights of their own,
    /// and whether it is in a volume that keeps rain and snow out. In one the amount of a
    /// SilverLining weather goes to 0, which is heard as well as seen.
    pub fn look_from(&mut self, height: f32, sheltered: bool) {
        self.camera = height;
        self.sheltered = sheltered;
    }

    /// The cloud layers of a SilverLining weather that are seen at `time`, the farthest first.
    pub fn layers(&self, time: f32) -> Vec<SeenLayer<'_>> {
        let WeatherBlueprint::SilverLining(weather) = &self.weather else {
            return Vec::new();
        };
        Change::of(weather, minutes(self.start, time))
            .map(|change| change.layers(weather, self.camera))
            .unwrap_or_default()
    }

    /// The SilverLining weather, if it is one.
    pub fn silver_lining(&self) -> Option<&SilverLiningWeather> {
        match &self.weather {
            WeatherBlueprint::SilverLining(weather) => Some(weather),
            WeatherBlueprint::Pattern(_) => None,
        }
    }

    /// `SetCurrentWeatherEventChain` (rules 16 and 22).
    pub fn set_chain(&mut self, name: &str, time: f32) {
        self.wanted = self
            .extension
            .chains
            .iter()
            .any(|chain| chain.name == name)
            .then(|| name.to_owned());
        if let Some(running) = &mut self.running {
            let now = minutes(running.start, time);
            running.replaced = Some(running.replaced.map_or(now, |earlier| earlier.min(now)));
        }
    }

    /// Saves how far the weather has got, or puts it back. The scenario's weather has to be there.
    pub fn keep(&mut self, archive: &mut Archive) {
        archive.value("start", &mut self.start);
        archive.value("wanted", &mut self.wanted);
        archive.value("ramp", &mut self.ramp);
        archive.value("last", &mut self.last_time);
        let mut running: Vec<_> = self.running.take().into_iter().collect();
        archive.list("chain", &mut running, Running::default, |archive, own| {
            archive.value("number", &mut own.chain);
            archive.value("start", &mut own.start);
            archive.value("restarted", &mut own.restarted);
            archive.value("replaced", &mut own.replaced);
        });
        let known = |own: &Running| own.chain < self.extension.chains.len();
        self.running = running.pop().filter(known);
    }

    /// The `TextureID` of a legacy weather's particles of type `kind`; empty for none.
    pub fn particle_texture(&self, kind: usize) -> &str {
        match &self.weather {
            WeatherBlueprint::Pattern(pattern) => {
                pattern.looks.get(kind).map_or("", |look| &look.texture)
            }
            WeatherBlueprint::SilverLining(_) => "",
        }
    }

    /// The weather at `time`, seconds since midnight. `sky_fog` is the sky blueprint's fog then.
    /// Scripts' chains move on each time this is called.
    pub fn update(&mut self, time: f32, sky_fog: Fog) -> Conditions {
        let passed = minutes(self.start, time);
        match &self.weather {
            // Rule 23: a chain is remembered but never runs.
            WeatherBlueprint::SilverLining(weather) => {
                let mut result = silver_lining(weather, passed, sky_fog, self.camera);
                // `cSilverLiningWeather::Update` moves the amount by one unit per second.
                // ASSUMPTION(Q101): the step is the game clock's time since the last call
                // (the original's is real time, at most 1/15 s a frame).
                let step = self
                    .last_time
                    .map_or(0.0, |last| (time - last).rem_euclid(DAY))
                    .min(DAY / 2.0);
                self.last_time = Some(time);
                let target = if self.sheltered {
                    0.0
                } else {
                    result.precipitation_density
                };
                self.ramp = if target > self.ramp {
                    (self.ramp + step).min(target)
                } else {
                    (self.ramp - step).max(target)
                };
                result.precipitation_density = self.ramp;
                result
            }
            WeatherBlueprint::Pattern(pattern) => {
                let mut result = legacy(pattern, passed, sky_fog);
                if self.running.is_none()
                    && let Some(name) = self.wanted.take()
                {
                    let chains = &self.extension.chains;
                    self.running =
                        chains
                            .iter()
                            .position(|chain| chain.name == name)
                            .map(|chain| Running {
                                chain,
                                start: time,
                                restarted: false,
                                replaced: None,
                            });
                }
                if let Some(running) = &mut self.running {
                    match overlay(&self.extension, running, time, sky_fog) {
                        Some((chain, weight)) => {
                            // Rule 21: the type numbers stay the pattern's.
                            let kept = result;
                            result = blend(result, chain, weight);
                            result.weather_type = kept.weather_type;
                            result.precipitation_type = kept.precipitation_type;
                            // Not done: a chain's own `PrecipitationDescription` is not read (rule 17).
                            result.look = kept.look;
                        }
                        None => self.running = None,
                    }
                }
                result
            }
        }
    }
}

/// The chain's weather and its weight (rules 17 to 20). `None` when the chain is over.
fn overlay(
    extension: &WeatherExtension,
    running: &mut Running,
    time: f32,
    sky_fog: Fog,
) -> Option<(Conditions, f32)> {
    let chain: &EventChain = &extension.chains[running.chain];
    let named = |name: &str| {
        let found = extension.weathers.iter().find(|(n, _)| n == name);
        found.map(|(_, kind)| kind)
    };
    let events: Vec<_> = chain
        .events
        .iter()
        .filter_map(|(name, duration)| Some((named(name)?, *duration)))
        .collect();
    let total: f32 = chain.events.iter().map(|(_, duration)| duration).sum();
    let length = (total + chain.blend_out).max(chain.locations_end);
    let mut now = minutes(running.start, time);
    if running.replaced.is_none()
        && chain.loop_mode == LoopMode::Restart
        && now > length
        && length > 0.0
    {
        let over = length * (now / length).floor();
        running.start = (running.start + over * 60.0).rem_euclid(DAY);
        running.restarted = true;
        now -= over;
    }
    let stops = running.replaced.is_some() || chain.loop_mode == LoopMode::Stop;
    let fade_from = running.replaced.map_or(total, |at| at.min(total));
    let faded = now >= fade_from + chain.blend_out;
    if stops && faded && (running.replaced.is_some() || now > length) {
        return None;
    }

    let (index, start) = current(&events, now, |event| event.1)?;
    let of = |index: usize| state(events[index].0, CLEAR, sky_fog);
    let weather = match index.checked_sub(1) {
        Some(before) => {
            let weight = progress(now - start, events[index].0.blend_in);
            blend(of(before), of(index), weight)
        }
        None => of(index),
    };
    let fade_in = if running.restarted {
        1.0
    } else {
        progress(now, events[0].0.blend_in)
    };
    let fade_out = if stops && now > fade_from {
        1.0 - progress(now - fade_from, chain.blend_out)
    } else {
        1.0
    };
    Some((weather, fade_in * fade_out))
}

#[cfg(test)]
mod tests;

//! The weather as time goes by (rules 9–25).

use std::f32::consts::{PI, TAU};

use world::{
    CLEAR, EventChain, Fog, LoopMode, STORM, SilverLiningType, SilverLiningWeather,
    WeatherBlueprint, WeatherExtension, WeatherPattern, WeatherType,
};

use crate::{DAY, mix, mix3};

/// The weather at one moment.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Conditions {
    /// `Weather_Type`: clear, overcast, rain or storm.
    pub weather_type: usize,
    pub precipitation_type: i32,
    pub precipitation_density: f32,
    pub precipitation_speed: f32,
    pub wind_direction: f32,
    pub wind_speed: f32,
    /// The clouds' `c`, 0 to 1.
    pub darkening: f32,
    pub fog: Fog,
    /// The fog's colour is a SilverLining blueprint's own, to be multiplied by the ambient light.
    pub fog_takes_ambient: bool,
}

/// Where a SilverLining weather's fog ends without an override, metres: hardly any haze.
const SILVER_LINING_FOG_END: f32 = 20_000.0;

/// A chain a script has started.
#[derive(Debug)]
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
}

/// Minutes of time of day from `from` to `to`.
fn minutes(from: f32, to: f32) -> f32 {
    (to - from).rem_euclid(DAY) / 60.0
}

/// How far a blend that takes `duration` is after `passed`.
fn progress(passed: f32, duration: f32) -> f32 {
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
        wind_direction: (from.wind_direction + turn * weight).rem_euclid(TAU),
        wind_speed: number(from.wind_speed, to.wind_speed),
        darkening: number(from.darkening, to.darkening),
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
        wind_direction: kind.wind_direction,
        wind_speed: kind.wind_speed,
        darkening: kind.darkening,
        fog: kind.fog.unwrap_or(sky_fog),
        fog_takes_ambient: false,
    }
}

/// Rules 11 to 13.
fn legacy(pattern: &WeatherPattern, passed: f32, sky_fog: Fog) -> Conditions {
    let of = |weather: usize| {
        let weather = weather.min(STORM);
        state(&pattern.types[weather], weather, sky_fog)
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
fn silver_lining(weather: &SilverLiningWeather, passed: f32, sky_fog: Fog) -> Conditions {
    let named = |name: &str| weather.types.iter().find(|kind| kind.name == name);
    let mut changes: Vec<_> = weather
        .transitions
        .iter()
        .filter(|change| passed > change.time)
        .filter_map(|change| Some((change, named(&change.name)?)))
        .collect();
    changes.sort_by(|a, b| a.0.time.total_cmp(&b.0.time));
    let first = weather.types.first().cloned().unwrap_or_default();
    let (from, to, weight) = match changes.as_slice() {
        [] => (&first, &first, 1.0),
        [rest @ .., (change, kind)] => (
            rest.last().map_or(&first, |(_, kind)| kind),
            *kind,
            progress(passed - change.time, change.duration),
        ),
    };
    // The sound's `Weather_Type` comes from the legacy pattern's event list, which a SilverLining
    // weather never runs: it stays clear, whatever the archetype (spec: environment, Q70).
    let weather_type = CLEAR;
    // The sky blueprint's distances are not used. Its colour stands in for the library's horizon.
    let (colour, end) = weather
        .fog_override
        .unwrap_or((sky_fog.colour, SILVER_LINING_FOG_END));
    let of = |kind: &SilverLiningType| Conditions {
        weather_type,
        precipitation_type: kind.precipitation_type,
        precipitation_density: kind.precipitation_density,
        precipitation_speed: 1.0,
        wind_direction: kind.wind_direction,
        wind_speed: kind.wind_speed,
        darkening: 0.5,
        fog: Fog {
            colour,
            start: 0.0,
            end,
        },
        fog_takes_ambient: weather.fog_override.is_some(),
    };
    let (from, to) = (of(from), of(to));
    let mut blended = blend(from, to, weight);
    // The new type's precipitation is the target from the moment it starts; the amount only
    // ramps towards it (in `WeatherController::update`), so it does not follow the blend.
    blended.precipitation_density = to.precipitation_density;
    blended.precipitation_type = to.precipitation_type;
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

    /// The weather at `time`, seconds since midnight. `sky_fog` is the sky blueprint's fog then.
    /// Scripts' chains move on each time this is called.
    pub fn update(&mut self, time: f32, sky_fog: Fog) -> Conditions {
        let passed = minutes(self.start, time);
        match &self.weather {
            // Rule 23: a chain is remembered but never runs.
            WeatherBlueprint::SilverLining(weather) => {
                let mut result = silver_lining(weather, passed, sky_fog);
                // `cSilverLiningWeather::Update` moves the amount by one unit per second.
                // ASSUMPTION(Q101): the step is the game clock's time since the last call
                // (the original's step source is unknown), and the camera is always inside the
                // layers (they are infinite in every shipped file).
                let step = self
                    .last_time
                    .map_or(0.0, |last| (time - last).rem_euclid(DAY))
                    .min(DAY / 2.0);
                self.last_time = Some(time);
                let target = result.precipitation_density;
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
mod tests {
    use world::{RAIN, WeatherEvent};

    use super::*;

    const SKY: Fog = Fog {
        colour: [0.0; 3],
        start: 100.0,
        end: 1100.0,
    };

    fn kind(density: f32, blend_in: f32) -> WeatherType {
        WeatherType {
            precipitation_density: density,
            blend_in,
            ..Default::default()
        }
    }

    fn pattern() -> WeatherBlueprint {
        let mut types = [kind(0.0, 4.0); 4];
        types[RAIN] = kind(1.0, 4.0);
        types[RAIN].fog = Some(Fog { end: 500.0, ..SKY });
        let event = |weather, minutes| WeatherEvent { weather, minutes };
        WeatherBlueprint::Pattern(WeatherPattern {
            types,
            events: vec![event(CLEAR, 10.0), event(RAIN, 10.0)],
        })
    }

    fn controller(extension: WeatherExtension) -> WeatherController {
        // Just before midnight, so that the clock wraps during the tests.
        WeatherController::new(pattern(), extension, DAY - 60.0)
    }

    /// The time of day `minute` minutes after the controller's start.
    fn at(minute: f32) -> f32 {
        (DAY - 60.0 + minute * 60.0).rem_euclid(DAY)
    }

    #[test]
    fn events_blend_in_and_the_last_one_stays() {
        let mut weather = controller(WeatherExtension::default());
        assert_eq!(weather.update(at(9.0), SKY).precipitation_density, 0.0);
        let half = weather.update(at(12.0), SKY);
        assert_eq!((half.precipitation_density, half.fog.end), (0.5, 800.0));
        assert_eq!(half.weather_type, RAIN);
        assert_eq!(weather.update(at(500.0), SKY).precipitation_density, 1.0);
    }

    fn extension(loop_mode: LoopMode) -> WeatherExtension {
        let chain = |name: &str| EventChain {
            name: name.to_owned(),
            blend_out: 2.0,
            loop_mode,
            events: vec![("snow".to_owned(), 4.0)],
            locations_end: 0.0,
        };
        WeatherExtension {
            weathers: vec![("snow".to_owned(), kind(0.8, 2.0))],
            chains: vec![chain("a"), chain("b")],
        }
    }

    fn density(weather: &mut WeatherController, minute: f32) -> f32 {
        weather.update(at(minute), SKY).precipitation_density
    }

    #[test]
    fn a_chain_fades_in_and_out() {
        let mut weather = controller(extension(LoopMode::Stop));
        weather.set_chain("a", at(0.0));
        assert_eq!(density(&mut weather, 0.0), 0.0);
        assert!((density(&mut weather, 1.0) - 0.4).abs() < 1e-4);
        assert!((density(&mut weather, 3.0) - 0.8).abs() < 1e-4);
        assert!((density(&mut weather, 5.0) - 0.4).abs() < 1e-4);
        assert_eq!(density(&mut weather, 7.0), 0.0);
        assert!(weather.running.is_none());
    }

    #[test]
    fn a_new_chain_waits_for_the_old_one() {
        let mut weather = controller(extension(LoopMode::Restart));
        weather.set_chain("a", at(0.0));
        density(&mut weather, 0.0);
        // Restarted chains stay at full weight.
        assert!((density(&mut weather, 7.0) - 0.8).abs() < 1e-4);
        weather.set_chain("b", at(7.0));
        assert!((density(&mut weather, 8.0) - 0.4).abs() < 1e-4);
        assert_eq!(density(&mut weather, 9.0), 0.0);
        assert!(weather.running.is_none());
        density(&mut weather, 9.5);
        assert_eq!(weather.running.as_ref().map(|r| r.chain), Some(1));
        weather.set_chain("nothing", at(9.5));
        density(&mut weather, 12.0);
        density(&mut weather, 13.0);
        assert!(weather.running.is_none());
    }

    #[test]
    fn silver_lining_has_its_own_fog() {
        let fog = |fog_override| {
            let weather = WeatherBlueprint::SilverLining(SilverLiningWeather {
                fog_override,
                ..Default::default()
            });
            WeatherController::new(weather, WeatherExtension::default(), 0.0).update(1.0, SKY)
        };
        let plain = fog(None);
        assert_eq!((plain.fog.start, plain.fog.end), (0.0, 20_000.0));
        assert!(!plain.fog_takes_ambient);
        let foggy = fog(Some(([0.5, 0.6, 0.7], 500.0)));
        assert_eq!((foggy.fog.start, foggy.fog.end), (0.0, 500.0));
        assert_eq!(foggy.fog.colour, [0.5, 0.6, 0.7]);
        assert!(foggy.fog_takes_ambient);
    }

    #[test]
    fn silver_lining_changes_after_its_time() {
        let kind = |name: &str, density| SilverLiningType {
            name: name.to_owned(),
            precipitation_density: density,
            ..Default::default()
        };
        let weather = WeatherBlueprint::SilverLining(SilverLiningWeather {
            types: vec![kind("", 0.0), kind("wet", 1.0)],
            transitions: vec![world::SilverLiningTransition {
                name: "wet".to_owned(),
                time: 10.0,
                duration: 2.0,
            }],
            archetype: "eWeatherTypeRain".to_owned(),
            ..Default::default()
        });
        let mut weather = WeatherController::new(weather, WeatherExtension::default(), 0.0);
        assert_eq!(weather.update(600.0, SKY).precipitation_density, 0.0);
        // The new type's amount is the target as soon as its time has passed, and one second of
        // clock is enough to reach a full one.
        let start = weather.update(600.5, SKY);
        assert_eq!(start.precipitation_density, 0.5);
        let half = weather.update(660.0, SKY);
        assert_eq!((half.precipitation_density, half.darkening), (1.0, 0.5));
        // And back down at one unit per second when the type changes back.
        // A rain archetype does not make the ambient sounds rain: `Weather_Type` stays 0.
        assert_eq!(half.weather_type, CLEAR);
        // The sky blueprint's fog distances play no part.
        assert_eq!((half.fog.start, half.fog.end), (0.0, 20_000.0));
    }
}

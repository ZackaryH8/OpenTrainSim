//! Weather going through its events.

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
fn rain_shortens_the_view() {
    // The library's 2.1 km of sight in 15 mm an hour, 1.36 km in 30.
    assert!((rain_fog_end(15.0) - 700.3).abs() < 1.0);
    assert!((rain_fog_end(30.0) - 452.5).abs() < 1.0);
    assert_eq!(rain_fog_end(90.0), rain_fog_end(30.0));
    assert_eq!(rain_fog_end(0.0), 20_000.0);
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

#[test]
fn a_saved_chain_goes_on_where_it_was() {
    let mut first = controller(extension(LoopMode::Restart));
    first.set_chain("a", at(0.0));
    density(&mut first, 0.0);
    density(&mut first, 7.0);
    first.set_chain("b", at(7.0));
    density(&mut first, 7.5);
    let mut second = WeatherController::new(pattern(), extension(LoopMode::Restart), 0.0);
    let keep = WeatherController::keep;
    let (before, after) = saves::transfer(&mut first, &mut second, keep);
    assert_eq!(before, after);
    for minute in [8.0, 9.0, 9.5, 10.5, 30.0] {
        assert_eq!(density(&mut first, minute), density(&mut second, minute));
    }
    assert_eq!(second.running.as_ref().map(|r| r.chain), Some(1));
}

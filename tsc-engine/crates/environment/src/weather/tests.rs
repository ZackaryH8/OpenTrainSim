//! Weather going through its events.

use world::{CloudLayer, RAIN, SilverLiningTransition, WeatherEvent};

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
        ..Default::default()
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
            types: vec![SilverLiningType::default()],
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

/// A layer that lets `rate` mm an hour of `kind` fall.
fn falling(kind: i32, wet_snow: bool, rate: f32) -> CloudLayer {
    CloudLayer {
        precipitation: Some(kind),
        wet_snow,
        precipitation_rate: rate,
        ..CloudLayer::default()
    }
}

fn seen(layer: &CloudLayer, fade: f32) -> SeenLayer<'_> {
    SeenLayer {
        number: 0,
        layer,
        fade,
        base: layer.base_altitude,
    }
}

#[test]
fn what_falls_shortens_the_view() {
    let end = |layers: &[CloudLayer]| {
        let seen: Vec<_> = layers.iter().map(|layer| seen(layer, 1.0)).collect();
        Falls::of(&seen).fog_end()
    };
    let rain = |rate| falling(PRECIPITATION_RAIN, false, rate);
    // The library's 2.1 km of sight in 15 mm an hour, 1.36 km in 30.
    assert!((end(&[rain(15.0)]) - 700.3).abs() < 1.0);
    assert!((end(&[rain(30.0)]) - 452.5).abs() < 1.0);
    assert_eq!(end(&[rain(90.0)]), end(&[rain(30.0)]));
    assert_eq!(end(&[rain(0.0)]), 20_000.0);
    assert_eq!(end(&[]), 20_000.0);
    let sleet = falling(PRECIPITATION_SLEET, false, 15.0);
    assert_eq!(end(std::slice::from_ref(&sleet)), end(&[rain(15.0)]));
    // 159 m of sight in 5 mm of dry snow an hour.
    let snow = |wet| falling(PRECIPITATION_SNOW, wet, 5.0);
    assert!((end(&[snow(false)]) - 52.9).abs() < 0.1);
    assert!((end(&[snow(true)]) - 448.1).abs() < 0.5);
    // Different ones add up, the later of the same counts.
    assert!((end(&[rain(15.0), sleet]) - 350.1).abs() < 1.0);
    assert_eq!(end(&[rain(30.0), rain(15.0)]), end(&[rain(15.0)]));
}

#[test]
fn the_nearest_layer_makes_the_fog_of_a_change() {
    let layer = |rate, base_altitude| CloudLayer {
        base_altitude,
        ..falling(PRECIPITATION_RAIN, false, rate)
    };
    let kind = |name: &str, rate, base| SilverLiningType {
        name: name.to_owned(),
        layers: vec![layer(rate, base)],
        ..SilverLiningType::default()
    };
    let end = |first: &str, second: &str, passed, heights: [f32; 2], camera| {
        let mut types = vec![
            kind("light", 6.0, heights[0]),
            kind("heavy", 30.0, heights[1]),
        ];
        types.sort_by_key(|kind| kind.name != first);
        let other = types.iter().find(|kind| kind.name == second).unwrap();
        let change = SilverLiningTransition {
            name: other.name.clone(),
            time: 10.0,
            duration: 10.0,
        };
        let weather = SilverLiningWeather {
            types,
            transitions: vec![change],
            ..SilverLiningWeather::default()
        };
        silver_lining(&weather, passed, Fog::default(), camera)
            .fog
            .end
    };
    let of = |rate, faded_in| {
        let layer = falling(PRECIPITATION_RAIN, false, rate);
        Falls::of(&[seen(&layer, faded_in)]).fog_end()
    };
    // Equally high: the later in the file.
    let level = [1000.0; 2];
    assert_eq!(end("light", "heavy", 5.0, level, 0.0), of(6.0, 1.0));
    assert_eq!(end("light", "heavy", 15.0, level, 0.0), of(30.0, 0.5));
    assert_eq!(end("heavy", "light", 15.0, level, 0.0), of(6.0, 0.5));
    assert_eq!(end("heavy", "light", 30.0, level, 0.0), of(6.0, 1.0));
    // Otherwise the lower from below and the higher from above, wherever it is in the file.
    let apart = [1000.0, 2000.0];
    for (first, second) in [("light", "heavy"), ("heavy", "light")] {
        assert_eq!(end(first, second, 15.0, apart, 0.0), of(6.0, 0.5));
        assert_eq!(end(first, second, 15.0, apart, 2500.0), of(30.0, 0.5));
    }
}

#[test]
fn nothing_falls_above_the_clouds() {
    let kind = SilverLiningType {
        precipitation_density: 1.0,
        layers: vec![CloudLayer {
            base_altitude: 2000.0,
            thickness: 500.0,
            ..falling(PRECIPITATION_RAIN, false, 30.0)
        }],
        ..SilverLiningType::default()
    };
    let weather = SilverLiningWeather {
        types: vec![kind],
        ..SilverLiningWeather::default()
    };
    let amount =
        |camera| silver_lining(&weather, 1.0, Fog::default(), camera).precipitation_density;
    assert_eq!(amount(1500.0), 1.0);
    assert_eq!(amount(2100.0), 0.0);
}

#[test]
fn silver_lining_changes_after_its_time() {
    let kind = |name: &str, density| SilverLiningType {
        name: name.to_owned(),
        precipitation_density: density,
        layers: vec![CloudLayer {
            base_altitude: 1000.0,
            ..Default::default()
        }],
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

#[test]
fn a_shelter_stops_what_falls() {
    let kind = SilverLiningType {
        precipitation_density: 1.0,
        layers: vec![CloudLayer {
            base_altitude: 2000.0,
            ..falling(PRECIPITATION_RAIN, false, 30.0)
        }],
        ..SilverLiningType::default()
    };
    let weather = WeatherBlueprint::SilverLining(SilverLiningWeather {
        types: vec![kind],
        ..SilverLiningWeather::default()
    });
    let mut weather = WeatherController::new(weather, WeatherExtension::default(), 0.0);
    weather.update(0.0, SKY);
    assert_eq!(weather.update(2.0, SKY).precipitation_density, 1.0);
    weather.look_from(0.0, true);
    let inside = weather.update(2.5, SKY);
    assert_eq!(inside.precipitation_density, 0.5);
    // The fog stays.
    assert_eq!(inside.falls.rain, 30.0);
    weather.look_from(0.0, false);
    assert_eq!(weather.update(3.0, SKY).precipitation_density, 1.0);
}

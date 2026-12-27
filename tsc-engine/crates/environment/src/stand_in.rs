//! The legacy weather that stands in for a SilverLining one (rule 10).

/// Seconds since midnight from which, and before which, it is night for the choice.
const NIGHT_FROM: f32 = 17.0 * 3600.0;
const NIGHT_UNTIL: f32 = 6.0 * 3600.0;

/// The name of the core weather blueprint the game shows in place of a SilverLining one with
/// this `WeatherArchetype`, loaded at `time` seconds since midnight.
pub fn stand_in_weather(archetype: &str, time: f32) -> &'static str {
    let night = !(NIGHT_UNTIL..NIGHT_FROM).contains(&time);
    let pick = |day, dark| if night { dark } else { day };
    match archetype {
        "eWeatherTypeOvercast" => pick("RW_Overcast", "RW_Night_Overcast"),
        "eWeatherTypeRain" => "RW_Overcast_HeavyRain",
        "eWeatherTypeStorm" => "RW_Stormy_HeavyRain",
        "eWeatherTypeCloudy" => pick("RW_Cloudy", "RW_Night_Cloudy"),
        "eWeatherTypeFoggy" => pick("RW_Foggy", "RW_Night_Foggy"),
        "eWeatherTypeCloudySnow" => pick("RW_Foggy_Snow", "RW_Overcast_Snow"),
        _ => "RW_Clear",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn night_runs_from_five_to_six() {
        let at = |hour: f32| stand_in_weather("eWeatherTypeCloudy", hour * 3600.0);
        assert_eq!(at(6.0), "RW_Cloudy");
        assert_eq!(at(16.9), "RW_Cloudy");
        assert_eq!(at(17.0), "RW_Night_Cloudy");
        assert_eq!(at(5.9), "RW_Night_Cloudy");
        assert_eq!(stand_in_weather("", 0.0), "RW_Clear");
    }
}

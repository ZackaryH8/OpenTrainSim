//! The sun, the moon and the colours of the lights (rules 1–8).
//!
//! In its deferred mode the game lights with one light. Without it, it adds a back fill and a
//! light from below.

use std::f32::consts::PI;

use world::{Fog, Rgb, SkyBlueprint, SkyBody, SkyColours};

use crate::{DAY, mix, mix3};

/// The player profile's light settings.
#[derive(Debug, Clone, Copy)]
pub struct Levels {
    pub ambient: f32,
    pub contrast: f32,
}

impl Default for Levels {
    fn default() -> Self {
        Self {
            ambient: 10.0,
            contrast: 10.0,
        }
    }
}

/// A light that comes from one direction everywhere.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Light {
    /// Unit vector towards where it comes from: X east, Y up, Z north.
    pub towards: [f32; 3],
    pub colour: Rgb,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Lighting {
    /// The sun by day, the moon by night (rule 7).
    pub main: Light,
    /// The back fill and the up light, for use without deferred mode (rule 8).
    pub fill: [Light; 2],
    pub ambient: Rgb,
    /// The sky at the horizon and overhead.
    pub lower_sky: Rgb,
    pub upper_sky: Rgb,
    /// What the sky dome shows round the sun, and how tight it is.
    pub sun_glare: Rgb,
    pub glare_amount: f32,
    /// See [`SkyColours::gradient_height`].
    pub gradient_height: f32,
    pub cloud: Rgb,
    /// Unit vectors towards the sun and the moon themselves, also while they are down.
    pub sun: [f32; 3],
    pub moon: [f32; 3],
}

/// The sky blueprint's colours at `time`, seconds since midnight (rule 4).
pub fn colours_at(sky: &SkyBlueprint, time: f32) -> SkyColours {
    let entries = &sky.colours;
    let Some(last) = entries.len().checked_sub(1) else {
        return SkyColours::default();
    };
    let time = time.rem_euclid(DAY);
    let at = entries
        .iter()
        .rposition(|entry| entry.time <= time)
        .unwrap_or(last);
    let (from, to) = (entries[at], entries[(at + 1) % entries.len()]);
    let span = (to.time - from.time).rem_euclid(DAY);
    let weight = if span > 0.0 {
        ((time - from.time).rem_euclid(DAY) / span).min(1.0)
    } else {
        0.0
    };
    let colour = |a, b| mix3(a, b, weight);
    SkyColours {
        time,
        upper_sky: colour(from.upper_sky, to.upper_sky),
        lower_sky: colour(from.lower_sky, to.lower_sky),
        sun_light: colour(from.sun_light, to.sun_light),
        moon_light: colour(from.moon_light, to.moon_light),
        back_fill: colour(from.back_fill, to.back_fill),
        up_light: colour(from.up_light, to.up_light),
        ambient: colour(from.ambient, to.ambient),
        sun_glare: colour(from.sun_glare, to.sun_glare),
        glare_amount: mix(from.glare_amount, to.glare_amount, weight),
        gradient_height: mix(from.gradient_height, to.gradient_height, weight),
        cloud: colour(from.cloud, to.cloud),
        fog: colour(from.fog, to.fog),
        fog_start: mix(from.fog_start, to.fog_start, weight),
        fog_end: mix(from.fog_end, to.fog_end, weight),
    }
}

/// The fog of the sky blueprint at `time`.
pub fn sky_fog(sky: &SkyBlueprint, time: f32) -> Fog {
    let colours = colours_at(sky, time);
    Fog {
        colour: colours.fog,
        start: colours.fog_start,
        end: colours.fog_end,
    }
}

/// Where a body is, as a unit vector towards it (rules 1 and 2).
fn position(body: &SkyBody, time: f32) -> [f32; 3] {
    let since = |from: f32, to: f32| (to - from).rem_euclid(DAY);
    let up = since(body.rise, body.set);
    let after_rise = since(body.rise, time);
    let angle = if after_rise < up {
        PI * after_rise / up
    } else {
        PI + PI * since(body.set, time) / since(body.set, body.rise).max(1.0)
    };
    let (sine, cosine) = angle.sin_cos();
    [cosine, sine * body.azimuth.cos(), sine * body.azimuth.sin()]
}

/// The direction its light comes from: level from the east or west while it is down (rule 3).
fn source([x, y, z]: [f32; 3]) -> [f32; 3] {
    if y < 0.0 {
        [1.0_f32.copysign(x), 0.0, 0.0]
    } else {
        [x, y, z]
    }
}

/// Whether it is night, for lamps that switch themselves on and off with the time of day
/// (`DayNightCycle`): a hard switch, on from the sixth colour entry's time until the second's.
/// The default sky has them at 19:00 and 06:00. Fewer than six entries never gives night.
pub fn is_night(sky: &SkyBlueprint, time: f32) -> bool {
    let (Some(dusk), Some(dawn)) = (sky.colours.get(5), sky.colours.get(1)) else {
        return false;
    };
    let since = |from: f32, to: f32| (to - from).rem_euclid(DAY);
    since(dusk.time, dawn.time) > since(dusk.time, time)
}

/// The lights at `time`. `darkening` is the clouds' `c`, 0 to 1.
pub fn light(sky: &SkyBlueprint, time: f32, darkening: f32, levels: Levels) -> Lighting {
    let colours = colours_at(sky, time);
    // Rule 5.
    let strength = 0.6 + 0.4 * (1.0 - darkening.clamp(0.0, 1.0));
    let contrast = levels.contrast / 20.0 + 0.5;
    let level = levels.ambient / 10.0;
    let scaled = |colour: Rgb, by: f32| colour.map(|part| part * by);
    let clamped = |colour: Rgb, by: f32| colour.map(|part| (part * by).clamp(0.0, 1.0));
    let dimmed = |colour: Rgb| {
        let luminance = 0.30 * colour[0] + 0.59 * colour[1] + 0.11 * colour[2];
        colour.map(|part| strength * (luminance + strength * (part - luminance)))
    };

    let sun = position(&sky.sun, time);
    let (body, colour) = if sun[1] >= 0.0 {
        (sun, clamped(colours.sun_light, strength * contrast))
    } else {
        (
            position(&sky.moon, time),
            scaled(colours.moon_light, strength),
        )
    };
    let towards = source(body);
    let [x, y, z] = towards;
    let fill = [
        Light {
            towards: [-x, y, -z],
            colour: scaled(colours.back_fill, strength),
        },
        // From below, on the body's side: by where it is, not by where its light comes from.
        Light {
            towards: [body[0], -body[1], body[2]],
            colour: scaled(colours.up_light, strength),
        },
    ];
    Lighting {
        main: Light { towards, colour },
        fill,
        ambient: clamped(colours.ambient, strength * level),
        lower_sky: dimmed(colours.lower_sky),
        upper_sky: dimmed(colours.upper_sky),
        sun_glare: dimmed(colours.sun_glare),
        glare_amount: colours.glare_amount,
        gradient_height: colours.gradient_height,
        cloud: colours.cloud,
        sun,
        moon: position(&sky.moon, time),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOUR: f32 = 3600.0;

    fn entry(hour: f32, value: f32) -> SkyColours {
        SkyColours {
            time: hour * HOUR,
            sun_light: [value; 3],
            moon_light: [value; 3],
            ambient: [value; 3],
            ..Default::default()
        }
    }

    fn summer() -> SkyBlueprint {
        SkyBlueprint {
            sun: SkyBody {
                rise: 5.0 * HOUR,
                set: 21.0 * HOUR,
                azimuth: -1.0,
            },
            moon: SkyBody {
                rise: 20.0 * HOUR,
                set: 5.75 * HOUR,
                azimuth: 0.5,
            },
            colours: vec![entry(6.0, 0.2), entry(12.0, 0.8)],
            ..Default::default()
        }
    }

    fn close(a: [f32; 3], b: [f32; 3]) -> bool {
        a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-5)
    }

    #[test]
    fn the_sun_rises_east_passes_south_and_sets_west() {
        let sun = summer().sun;
        assert!(close(position(&sun, 5.0 * HOUR), [1.0, 0.0, 0.0]));
        let noon = position(&sun, 13.0 * HOUR);
        assert!(close(noon, [0.0, 1.0_f32.cos(), -1.0_f32.sin()]));
        assert!(position(&sun, 21.0 * HOUR - 1.0)[0] < -0.999);
        assert!(position(&sun, 1.0 * HOUR)[1] < 0.0);
    }

    #[test]
    fn colours_go_round_midnight() {
        let sky = summer();
        assert_eq!(colours_at(&sky, 9.0 * HOUR).ambient, [0.5; 3]);
        // Half way through the 18 hours from noon back to six.
        assert_eq!(colours_at(&sky, 21.0 * HOUR).ambient, [0.5; 3]);
    }

    #[test]
    fn darkening_takes_up_to_two_fifths() {
        let lit = light(&summer(), 12.0 * HOUR, 1.0, Levels::default());
        assert!(close(lit.main.colour, [0.48; 3]));
        assert!(close(lit.ambient, [0.48; 3]));
    }

    #[test]
    fn the_levels_scale_the_sun_and_ambient_but_not_the_moon() {
        let sky = summer();
        let default = light(&sky, 12.0 * HOUR, 0.0, Levels::default());
        let low = Levels {
            ambient: 5.0,
            contrast: 0.0,
        };
        let lit = light(&sky, 12.0 * HOUR, 0.0, low);
        assert!(close(lit.ambient, default.ambient.map(|part| part * 0.5)));
        assert!(close(
            lit.main.colour,
            default.main.colour.map(|part| part * 0.5)
        ));
        let night = light(&sky, 0.0, 0.0, Levels::default());
        assert!(close(
            light(&sky, 0.0, 0.0, low).main.colour,
            night.main.colour
        ));
    }

    #[test]
    fn the_moon_takes_over_at_night() {
        let lit = light(&summer(), 0.0, 0.0, Levels::default());
        assert!(close(lit.main.towards, position(&summer().moon, 0.0)));
    }

    #[test]
    fn the_back_fill_mirrors_the_light_and_the_up_light_comes_from_below() {
        let mut sky = summer();
        for colours in &mut sky.colours {
            colours.back_fill = [0.5; 3];
            colours.up_light = [0.25; 3];
        }
        let noon = light(&sky, 13.0 * HOUR, 1.0, Levels::default());
        let [x, y, z] = noon.main.towards;
        let [back, up] = noon.fill;
        assert!(close(back.towards, [-x, y, -z]));
        assert!(close(back.colour, [0.3; 3]));
        let [x, y, z] = noon.sun;
        assert!(close(up.towards, [x, -y, z]));
        assert!(close(up.colour, [0.15; 3]));

        let night = light(&sky, 0.0, 0.0, Levels::default());
        let [x, y, z] = night.moon;
        assert!(close(night.fill[0].towards, [-x, y, -z]));
        assert!(close(night.fill[1].towards, [x, -y, z]));
    }

    #[test]
    fn a_body_below_the_horizon_shines_level() {
        assert_eq!(source([-0.5, -0.5, 0.5]), [-1.0, 0.0, 0.0]);
    }

    #[test]
    fn night_runs_from_the_sixth_entry_to_the_second() {
        let mut sky = summer();
        sky.colours = [5.0, 6.0, 8.0, 12.0, 17.0, 19.0, 22.0, 24.0]
            .iter()
            .map(|hour| entry(*hour, 0.5))
            .collect();
        assert!(!is_night(&sky, 12.0 * HOUR));
        assert!(!is_night(&sky, 18.9 * HOUR));
        assert!(is_night(&sky, 19.1 * HOUR));
        assert!(is_night(&sky, 1.0 * HOUR));
        assert!(!is_night(&sky, 6.1 * HOUR));
        assert!(!is_night(&summer(), 0.0));
    }
}

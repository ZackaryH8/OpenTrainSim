//! The lights and the sky of a SilverLining weather, which come from the library and not from the
//! sky blueprint (spec: environment.md, "SilverLining colours and lights").

use atmosphere::{Air, Heavens, Moment, Overcast, Place};
use glam::DVec3;

use crate::{DAY, Levels, Light, Lighting};

/// The cloud darkening's factor: a SilverLining weather's `c` is always 0.5.
const STRENGTH: f32 = 0.8;

/// Seconds of the clock between two looks at the sky. In between, nothing changes.
const RELIGHT: f32 = 20.0;

/// The library's sky over one place on one day.
#[derive(Debug, Clone, PartialEq)]
pub struct LibrarySky {
    place: Place,
    /// Midnight of the day it starts on.
    day: Moment,
    /// Time of day at the start, seconds: an earlier one is the next day's.
    start: f32,
    lit: Lit,
}

#[derive(Debug, Clone, PartialEq)]
struct Lit {
    /// The time of day it was made for.
    time: f32,
    heavens: Heavens,
    air: Air,
}

impl Lit {
    fn new(place: Place, moment: &Moment, time: f32, height: f32, overcast: Overcast) -> Self {
        let heavens = Heavens::new(place, moment);
        let air = Air::new(&heavens, f64::from(height), overcast);
        Self { time, heavens, air }
    }
}

/// The hours the clocks of a place are ahead of universal time. `weather` and `route` are the
/// weather's and the route's own zones with what summer adds, if they have one.
pub fn time_zone(
    weather: Option<(f32, f32)>,
    route: Option<(f32, f32)>,
    longitude: f64,
    summer: bool,
) -> f64 {
    let hours = weather.or(route).map_or(longitude / 15.0, |(zone, more)| {
        f64::from(zone) + if summer { f64::from(more) } else { 0.0 }
    });
    if hours.abs() <= 12.0 { hours } else { 0.0 }
}

impl LibrarySky {
    /// `day` is the date, with the clock at `start` seconds.
    pub fn new(place: Place, day: Moment, start: f32) -> Self {
        let moment = Moment {
            seconds: f64::from(start),
            ..day
        };
        Self {
            place,
            day,
            start,
            lit: Lit::new(place, &moment, start, 0.0, Overcast::default()),
        }
    }

    /// Takes the time of day, seconds, the camera's height, metres, and the clouds. It is all worked
    /// out anew every 20 s, or if `at_once` says so.
    pub fn update(&mut self, time: f32, height: f32, overcast: Overcast, at_once: bool) {
        let passed = (time - self.lit.time).rem_euclid(DAY);
        if passed.min(DAY - passed) < RELIGHT && !at_once {
            return;
        }
        let days = f64::from(u8::from(time < self.start));
        let moment = Moment {
            seconds: f64::from(time) + days * f64::from(DAY),
            ..self.day
        };
        self.lit = Lit::new(self.place, &moment, time, height, overcast);
    }

    pub fn heavens(&self) -> &Heavens {
        &self.lit.heavens
    }

    pub fn air(&self) -> &Air {
        &self.lit.air
    }

    /// `blueprint`, the sky blueprint's lights, with the library's sun, moon and ambient light.
    pub fn light(&self, blueprint: Lighting, levels: Levels) -> Lighting {
        let Lit { heavens, air, .. } = &self.lit;
        let contrast = levels.contrast / 20.0 + 0.5;
        // ASSUMPTION(Q152): the library's sun, not the blueprint's, says when the moon takes over.
        let (body, colour) = if heavens.sun.y >= 0.0 {
            let colour = air.sun().as_vec3() * (STRENGTH * contrast);
            (heavens.sun, colour.min(glam::Vec3::ONE))
        } else {
            (heavens.moon, air.moon().as_vec3() * STRENGTH)
        };
        let towards = source(body);
        let ambient = air.ambient() as f32 * STRENGTH * levels.ambient / 10.0;
        let mut lighting = blueprint;
        lighting.main = Light {
            towards,
            colour: colour.to_array(),
        };
        lighting.fill[0].towards = [-towards[0], towards[1], -towards[2]];
        lighting.ambient = [ambient.clamp(0.0, 1.0); 3];
        lighting.sun = heavens.sun.as_vec3().to_array();
        lighting.moon = heavens.moon.as_vec3().to_array();
        lighting
    }
}

/// Where a body's light comes from: level from due east or west while it is down.
fn source(body: DVec3) -> [f32; 3] {
    if body.y < 0.0 {
        [1.0_f32.copysign(body.x as f32), 0.0, 0.0]
    } else {
        body.as_vec3().to_array()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LONDON: Place = Place {
        latitude: 51.5,
        longitude: -0.1,
    };

    fn sky(start: f32) -> LibrarySky {
        let day = Moment {
            year: 2012,
            month: 6,
            day: 21,
            seconds: 0.0,
            zone: 0.0,
        };
        LibrarySky::new(LONDON, day, start)
    }

    #[test]
    fn the_sun_lights_the_day_and_the_moon_the_night() {
        let noon = sky(12.0 * 3600.0).light(Lighting::default(), Levels::default());
        assert!((noon.main.colour[1] - 0.8).abs() < 1e-3, "{noon:?}");
        assert!((noon.ambient[0] - 0.8774 * 0.8).abs() < 1e-3);
        // From the south.
        assert!(noon.main.towards[2] < -0.4);
        let midnight = sky(0.0).light(Lighting::default(), Levels::default());
        assert!(midnight.main.colour.iter().all(|part| *part < 0.01));
        assert!((midnight.ambient[0] - 0.0532 * 0.8).abs() < 1e-3);
        assert_eq!(midnight.main.towards[1], 0.0);
    }

    #[test]
    fn it_is_lit_anew_every_twenty_seconds() {
        let mut sky = sky(40_000.0);
        let first = sky.clone();
        sky.update(40_019.0, 0.0, Overcast::default(), false);
        assert_eq!(sky, first);
        sky.update(40_020.0, 0.0, Overcast::default(), false);
        assert_ne!(sky.heavens(), first.heavens());
        // After midnight it is the next day.
        sky.update(39_000.0, 0.0, Overcast::default(), false);
        assert!(sky.heavens().years > first.heavens().years);
    }

    #[test]
    fn a_weathers_time_zone_comes_before_the_routes() {
        let weather = Some((1.0, 1.0));
        let route = Some((0.0, 1.0));
        assert_eq!(time_zone(weather, route, 7.5, true), 2.0);
        assert_eq!(time_zone(None, route, 7.5, true), 1.0);
        assert_eq!(time_zone(None, route, 7.5, false), 0.0);
        assert_eq!(time_zone(None, None, 7.5, true), 0.5);
    }
}

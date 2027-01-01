//! The route's sky and weather: what gets lit how, as the clock runs.

use std::path::PathBuf;

use assets::Library;
use atmosphere::{Moment, Place};
use environment::{
    CloudDrift, Conditions, Levels, LibrarySky, Lighting, WeatherController, is_night, light,
    overcast, sky_fog, stand_in_weather, time_zone,
};
use glam::{DVec3, Vec3};
use render::{Camera, CloudLayer, Dome, Environment, Light, Precipitation, Renderer, Sky};
use saves::Archive;
use world::{
    BlueprintId, Date, RouteProperties, ScenarioProperties, SkyBlueprint, WeatherBlueprint,
    WeatherExtension,
};

mod clouds;
mod dome;
mod heavens;
mod precipitation;
mod tga;

pub use precipitation::Shelter;

/// The core set's blueprints, used where a route or scenario names none.
const CORE: &str = "Kuju/RailSimulatorCore";

/// Spring, summer, autumn and winter.
const SUMMER: usize = 1;

/// The number of a scenario's `SEASON_...`: 0 spring, 1 summer, 2 autumn, 3 winter.
pub fn season_of(name: &str) -> i32 {
    match name {
        "SEASON_SPRING" => 0,
        "SEASON_AUTUMN" => 2,
        "SEASON_WINTER" => 3,
        _ => SUMMER as i32,
    }
}

pub struct Surroundings {
    skies: [Option<BlueprintId>; 4],
    route_weather: Option<BlueprintId>,
    sky: SkyBlueprint,
    weather: WeatherController,
    season: usize,
    time: f32,
    conditions: Conditions,
    /// The settings page's brightness and contrast.
    levels: Levels,
    /// How the wind has turned the cloud layers.
    drift: CloudDrift,
    falling: precipitation::Falling,
    /// The volumes near the camera that keep rain and snow out, and whether it is in one.
    shelters: Vec<Shelter>,
    sheltered: bool,
    /// The game's "Deferred Mode": lit by the sun or moon alone, and by lamps.
    deferred: bool,
    /// The sky model and pictures the renderer was last given.
    given: Option<String>,
    /// Where the route is, and the seconds its clocks are ahead of universal time.
    place: Place,
    zone: Option<[f32; 2]>,
    /// The folder of the SilverLining library.
    folder: PathBuf,
    /// The sky of a SilverLining weather, which the library makes and not the dome.
    open: Option<LibrarySky>,
    clouds: clouds::Clouds,
    eye: DVec3,
}

fn read(library: &Library, id: &BlueprintId) -> Option<Vec<u8>> {
    library
        .read_blueprint(&id.provider, &id.product, &id.path)?
        .inspect_err(|error| eprintln!("{}: {error}", id.path))
        .ok()
}

/// The blueprint `id` names, else the core set's `fallback`.
fn load<T: Default>(
    library: &Library,
    id: Option<&BlueprintId>,
    fallback: &str,
    parse: impl Fn(&[u8]) -> Result<T, world::Error>,
) -> T {
    let parse = |bytes: Vec<u8>| {
        parse(&bytes)
            .inspect_err(|error| eprintln!("{fallback}: {error}"))
            .ok()
    };
    id.and_then(|id| read(library, id))
        .and_then(parse)
        .or_else(|| {
            let (provider, product) = CORE.split_once('/')?;
            let bytes = library.read_blueprint(provider, product, fallback)?.ok()?;
            parse(bytes)
        })
        .unwrap_or_default()
}

/// The middle of England, for a route that does not say where it is.
const MIDDLE: Place = Place {
    latitude: 52.5,
    longitude: -1.5,
};

/// Midnight of a scenario's day, or of one in the middle of the season.
fn day_of(date: Option<&Date>, season: usize) -> Moment {
    let given = date.and_then(|date| {
        let month = u32::try_from(date.month).ok()?;
        let day = u32::try_from(date.day).ok()?;
        let real = (1800..2200).contains(&date.year) && (1..=12).contains(&month);
        (real && (1..=31).contains(&day)).then_some((date.year, month, day))
    });
    let (year, month, day) = given.unwrap_or((2012, [4, 7, 10, 1][season.min(3)], 15));
    Moment {
        year,
        month,
        day,
        seconds: 0.0,
        zone: 0.0,
    }
}

impl Surroundings {
    /// A route with no scenario, at `time` seconds since midnight.
    pub fn new(library: &Library, route: &RouteProperties, time: f32) -> Self {
        let mut new = Self {
            skies: route.skies.clone(),
            route_weather: route.weather.clone(),
            sky: SkyBlueprint::default(),
            weather: WeatherController::new(Default::default(), Default::default(), time),
            season: SUMMER,
            time,
            conditions: Conditions::default(),
            levels: Levels::default(),
            drift: CloudDrift::default(),
            falling: Default::default(),
            shelters: Vec::new(),
            sheltered: false,
            deferred: true,
            given: None,
            place: route.origin.map_or(MIDDLE, |[latitude, longitude]| Place {
                latitude: latitude.into(),
                longitude: longitude.into(),
            }),
            zone: route.time_zone,
            folder: heavens::folder(library),
            open: None,
            clouds: Default::default(),
            eye: DVec3::ZERO,
        };
        new.load(library, None, None, None, time);
        new
    }

    /// Takes the season and weather of a scenario, which starts now.
    pub fn start_scenario(&mut self, library: &Library, scenario: &ScenarioProperties) {
        self.season = season_of(&scenario.season) as usize;
        self.load(
            library,
            scenario.weather.as_ref(),
            scenario.weather_extension.as_ref(),
            Some(&scenario.date),
            scenario.start_time,
        );
    }

    fn load(
        &mut self,
        library: &Library,
        weather: Option<&BlueprintId>,
        extension: Option<&BlueprintId>,
        date: Option<&Date>,
        time: f32,
    ) {
        self.sky = load(
            library,
            self.skies[self.season].as_ref(),
            "TimeOfDay/Default.xml",
            SkyBlueprint::read,
        );
        let weather: WeatherBlueprint = load(
            library,
            weather.or(self.route_weather.as_ref()),
            "Weather/Default.xml",
            WeatherBlueprint::read,
        );
        let extension: WeatherExtension = extension
            .and_then(|id| read(library, id))
            .and_then(|bytes| {
                WeatherExtension::read(&bytes)
                    .inspect_err(|error| eprintln!("weather extension: {error}"))
                    .ok()
            })
            .unwrap_or_default();
        // Without the library's files the game falls back on another weather.
        let weather = match weather {
            WeatherBlueprint::SilverLining(silver) if !heavens::is_there(&self.folder) => {
                let name = stand_in_weather(&silver.archetype, time);
                load(
                    library,
                    None,
                    &format!("Weather/{name}.xml"),
                    WeatherBlueprint::read,
                )
            }
            weather => weather,
        };
        self.weather = WeatherController::new(weather, extension, time);
        self.clouds.begin();
        self.open = self.weather.silver_lining().map(|silver| {
            let route = self.zone.map(|[zone, more]| (zone / 3600.0, more / 3600.0));
            let summer = self.season == SUMMER;
            let day = Moment {
                zone: time_zone(silver.time_zone, route, self.place.longitude, summer),
                ..day_of(date, self.season)
            };
            LibrarySky::new(self.place, day, time)
        });
        self.begin_at(time);
    }

    /// Jumps to `time`, seconds since midnight.
    pub fn begin_at(&mut self, time: f32) {
        self.update_to(time, true);
    }

    /// Moves on to `time`, seconds since midnight.
    pub fn update(&mut self, time: f32) {
        self.update_to(time, false);
    }

    fn update_to(&mut self, time: f32, at_once: bool) {
        self.time = time.rem_euclid(86400.0);
        self.conditions = self
            .weather
            .update(self.time, sky_fog(&self.sky, self.time));
        if let Some(open) = &mut self.open {
            let height = self.eye.y as f32;
            let overcast = overcast(&self.weather.layers(self.time), height);
            open.update(self.time, height, overcast, at_once);
        }
    }

    /// Tells where the camera is, and the volumes round it that keep rain and snow out.
    pub fn look_from(&mut self, eye: DVec3, shelters: Vec<Shelter>) {
        self.sheltered = shelters.iter().any(|shelter| shelter.contains(eye));
        self.shelters = shelters;
        self.eye = eye;
        self.weather.look_from(eye.y as f32, self.sheltered);
    }

    /// Lets the wind turn the clouds, and rain or snow fall, for `seconds`.
    pub fn drift(&mut self, seconds: f32) {
        let Conditions {
            wind_direction,
            cloud_turn,
            ..
        } = self.conditions;
        self.drift.advance(seconds, wind_direction, cloud_turn);
        let layers = self.weather.layers(self.time);
        self.clouds.advance(seconds, &self.conditions, &layers);
        self.falling.advance(seconds);
    }

    /// Gives the renderer the dome this sky is drawn on, if it has not got it.
    pub fn prepare_sky(&mut self, library: &Library, renderer: &mut Renderer) {
        if let Some(open) = &self.open {
            let moon = open.heavens().moon_picture();
            let key = format!("moon {moon}");
            if self.given.as_ref() != Some(&key) {
                if let Some(art) = heavens::art(&self.folder, moon) {
                    renderer.set_open_sky(&art);
                }
                self.given = Some(key);
            }
            if let Some(weather) = self.weather.silver_lining() {
                let layers = self.weather.layers(self.time);
                let eye = self.eye;
                self.clouds
                    .prepare(renderer, &self.folder, weather, &layers, open, eye);
            }
            return;
        }
        let key = dome::key(&self.sky, self.season());
        if self.given.as_ref() != Some(&key) {
            dome::load(library, &self.sky, self.season(), renderer);
            self.given = Some(key);
        }
    }

    /// The clouds in an open sky, the farthest first.
    pub fn clouds(&self) -> Vec<&CloudLayer> {
        self.clouds.seen()
    }

    /// Whether they throw shadows.
    pub fn cloud_shadows(&self) -> bool {
        self.weather
            .silver_lining()
            .is_some_and(|weather| weather.terrain_shadows)
    }

    /// Gives the renderer the picture of the particles falling now.
    pub fn prepare_precipitation(&mut self, library: &Library, renderer: &mut Renderer) {
        let texture = self
            .conditions
            .look
            .and_then(|look| look.texture)
            .map_or("", |kind| self.weather.particle_texture(kind));
        self.falling
            .prepare(library, renderer, &self.conditions, texture);
    }

    /// Whether something keeps rain and snow off the camera.
    pub fn sheltered(&self) -> bool {
        self.sheltered
    }

    /// The rain or snow round `camera`. Call it once a frame.
    pub fn precipitation(&mut self, camera: &Camera) -> Option<Precipitation> {
        self.falling
            .frame(&self.conditions, camera, &self.shelters, self.sheltered)
    }

    /// Saves how far the weather and the clouds have got, or puts it back.
    pub fn keep(&mut self, archive: &mut Archive) {
        archive.section("weather", |archive| self.weather.keep(archive));
        if !archive.section("clouds", |archive| self.drift.keep(archive)) {
            self.drift = CloudDrift::default();
        }
        archive.section("cloud-layers", |archive| self.clouds.keep(archive));
        self.begin_at(self.time);
    }

    /// `SetCurrentWeatherEventChain`.
    pub fn set_chain(&mut self, name: &str) {
        self.weather.set_chain(name, self.time);
    }

    /// The settings page's brightness and contrast, 10 being the game's default for both.
    pub fn set_levels(&mut self, [ambient, contrast]: [u32; 2]) {
        self.levels = Levels {
            ambient: ambient as f32,
            contrast: contrast as f32,
        };
    }

    /// The game's "Deferred Mode" (`environment.md` rules 7 and 8).
    pub fn set_deferred(&mut self, deferred: bool) {
        self.deferred = deferred;
    }

    pub fn season(&self) -> i32 {
        self.season as i32
    }

    pub fn conditions(&self) -> &Conditions {
        &self.conditions
    }

    /// The time of day, in seconds since midnight.
    pub fn seconds(&self) -> f64 {
        f64::from(self.time)
    }

    /// 1 at night and 0 by day: whether lamps that follow the day are on.
    pub fn darkness(&self) -> f32 {
        f32::from(u8::from(is_night(&self.sky, self.time)))
    }

    /// Whether the sun is down.
    pub fn is_dark(&self) -> bool {
        let since = |from: f32, to: f32| (to - from).rem_euclid(86_400.0);
        let sun = &self.sky.sun;
        since(sun.set, sun.rise) > since(sun.set, self.time)
    }

    /// What the renderer needs for a picture from `camera`.
    pub fn environment(&self, camera: &Camera) -> Environment {
        let painted = light(&self.sky, self.time, self.conditions.darkening, self.levels);
        let mut fog = self.conditions.fog;
        // The air thickens exponentially, by 1 / (end − start) per metre (Q71).
        let depth = fog.end - fog.start;
        // Only fog that ends within a kilometre reaches into the sky.
        let near = ((1000.0 - fog.end) / 1000.0).clamp(0.0, 1.0);
        let mut in_sky = (near * near * (3.0 + 2.0 * near)).min(1.0);
        let (lit, background, sky);
        if let Some(open) = &self.open {
            lit = open.light(painted, self.levels);
            let ahead = camera.forward();
            let heading = f64::from(ahead.x.atan2(ahead.z));
            let horizon = open.air().sky().horizon(heading, camera.fov.into());
            let horizon = horizon.as_vec3().to_array();
            if self.conditions.fog_takes_ambient {
                // The library's ambient colour, which the player's level does not change.
                let ambient = open.air().ambient() as f32;
                fog.colour = fog.colour.map(|part| part * ambient);
            } else {
                // The library's own fog leaves the sky alone and has the colour of the horizon.
                in_sky = 0.0;
                fog.colour = horizon;
            }
            background = horizon;
            sky = Sky::Open(heavens::open_sky(open, in_sky));
        } else {
            lit = painted;
            // In deferred mode the distant haze takes its colour from the sky; only thick fog shows
            // the weather's.
            if self.deferred {
                let sky = sky_fog(&self.sky, self.time).colour;
                fog.colour = haze(sky, lit.upper_sky, fog.colour, in_sky);
            }
            // ASSUMPTION(Q120): below the dome's rim, the horizon's colour.
            background = std::array::from_fn(|i| {
                lit.lower_sky[i] + (fog.colour[i] - lit.lower_sky[i]) * in_sky
            });
            sky = Sky::Dome(self.dome(&lit, in_sky));
        }
        Environment {
            light: Light {
                towards: Vec3::from(lit.main.towards),
                colour: lit.main.colour,
            },
            ambient: lit.ambient,
            fill: (!self.deferred).then(|| {
                lit.fill.map(|light| Light {
                    towards: Vec3::from(light.towards),
                    colour: light.colour,
                })
            }),
            background,
            fog_colour: fog.colour,
            fog_density: if depth > 0.0 { 1.0 / depth } else { 0.0 },
            fog_range: [fog.start, fog.end],
            night: is_night(&self.sky, self.time),
            sky: Some(sky),
        }
    }

    fn dome(&self, lit: &Lighting, fog_amount: f32) -> Dome {
        Dome {
            upper: lit.upper_sky,
            lower: lit.lower_sky,
            glare: lit.sun_glare,
            glare_amount: lit.glare_amount,
            gradient_height: lit.gradient_height,
            cloud: lit.cloud,
            sun: Vec3::from(lit.sun),
            moon: Vec3::from(lit.moon),
            cloud_alphas: self.conditions.cloud_alphas,
            high_turn: self.drift.high(),
            storm_turn: self.drift.storm(),
            fog_amount,
        }
    }
}

/// The colour of the fog in deferred mode: from the sky blueprint's fog colour times the upper
/// sky's, towards the weather's as `amount` goes from 0 to 1.
fn haze(sky_fog: [f32; 3], upper_sky: [f32; 3], weather: [f32; 3], amount: f32) -> [f32; 3] {
    std::array::from_fn(|i| {
        let distant = sky_fog[i] * upper_sky[i];
        distant + (weather[i] - distant) * amount
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_scenario_without_a_date_is_in_its_season() {
        let date = Date {
            year: 2009,
            month: 5,
            day: 7,
        };
        let day = |date, season| {
            let Moment {
                year, month, day, ..
            } = day_of(date, season);
            (year, month, day)
        };
        assert_eq!(day(Some(&date), 3), (2009, 5, 7));
        let unset = Date { month: 0, ..date };
        assert_eq!(day(Some(&unset), 3), (2012, 1, 15));
        assert_eq!(day(None, SUMMER), (2012, 7, 15));
    }

    #[test]
    fn haze_goes_from_the_skys_colour_to_the_weathers() {
        let (sky, upper, weather) = ([1.0, 0.5, 0.0], [0.5; 3], [0.25; 3]);
        assert_eq!(haze(sky, upper, weather, 0.0), [0.5, 0.25, 0.0]);
        assert_eq!(haze(sky, upper, weather, 1.0), [0.25; 3]);
    }
}

//! The route's sky and weather: what gets lit how, as the clock runs.

use assets::Library;
use environment::{
    CloudDrift, Conditions, Levels, Lighting, WeatherController, is_night, light, sky_fog,
    stand_in_weather,
};
use glam::{DVec3, Vec3};
use render::{Camera, Environment, Light, Precipitation, Renderer, Sky};
use saves::Archive;
use world::{
    BlueprintId, RouteProperties, ScenarioProperties, SkyBlueprint, WeatherBlueprint,
    WeatherExtension,
};

mod dome;
mod precipitation;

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
        };
        new.load(library, None, None, time);
        new
    }

    /// Takes the season and weather of a scenario, which starts now.
    pub fn start_scenario(&mut self, library: &Library, scenario: &ScenarioProperties) {
        self.season = season_of(&scenario.season) as usize;
        self.load(
            library,
            scenario.weather.as_ref(),
            scenario.weather_extension.as_ref(),
            scenario.start_time,
        );
    }

    fn load(
        &mut self,
        library: &Library,
        weather: Option<&BlueprintId>,
        extension: Option<&BlueprintId>,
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
        // The sky dome shows the clouds of the weather the game would fall back on.
        let stand_in = match &weather {
            WeatherBlueprint::SilverLining(silver) => {
                let name = stand_in_weather(&silver.archetype, time);
                let path = format!("Weather/{name}.xml");
                match load(library, None, &path, WeatherBlueprint::read) {
                    WeatherBlueprint::Pattern(pattern) => Some(pattern),
                    WeatherBlueprint::SilverLining(_) => None,
                }
            }
            WeatherBlueprint::Pattern(_) => None,
        };
        self.weather = WeatherController::new(weather, extension, time);
        if let Some(pattern) = stand_in {
            self.weather.set_stand_in(pattern);
        }
        self.update(time);
    }

    /// Moves on to `time`, seconds since midnight.
    pub fn update(&mut self, time: f32) {
        self.time = time.rem_euclid(86400.0);
        self.conditions = self
            .weather
            .update(self.time, sky_fog(&self.sky, self.time));
    }

    /// Tells where the camera is, and the volumes round it that keep rain and snow out.
    pub fn look_from(&mut self, eye: DVec3, shelters: Vec<Shelter>) {
        self.sheltered = shelters.iter().any(|shelter| shelter.contains(eye));
        self.shelters = shelters;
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
        self.falling.advance(seconds);
    }

    /// Gives the renderer the dome this sky is drawn on, if it has not got it.
    pub fn prepare_sky(&mut self, library: &Library, renderer: &mut Renderer) {
        let key = dome::key(&self.sky, self.season());
        if self.given.as_ref() != Some(&key) {
            dome::load(library, &self.sky, self.season(), renderer);
            self.given = Some(key);
        }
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
        self.update(self.time);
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

    /// What the renderer needs.
    pub fn environment(&self) -> Environment {
        let lit = light(&self.sky, self.time, self.conditions.darkening, self.levels);
        // The same, but with the darkening of the sky the dome shows.
        let dome = light(
            &self.sky,
            self.time,
            self.conditions.sky_darkening,
            self.levels,
        );
        let mut fog = self.conditions.fog;
        if self.conditions.fog_takes_ambient {
            // The fog takes the library's ambient colour, which the player's level does not change.
            let level = Levels::default();
            let plain = light(&self.sky, self.time, self.conditions.darkening, level);
            fog.colour = std::array::from_fn(|i| fog.colour[i] * plain.ambient[i]);
        }
        // The air thickens exponentially, by 1 / (end − start) per metre (Q71).
        let depth = fog.end - fog.start;
        // Only fog that ends within a kilometre reaches into the sky.
        let near = ((1000.0 - fog.end) / 1000.0).clamp(0.0, 1.0);
        let mut in_sky = (near * near * (3.0 + 2.0 * near)).min(1.0);
        if self.conditions.silver_lining && !self.conditions.fog_takes_ambient {
            // The library's fog leaves the sky alone and has the colour of the sky at the horizon.
            in_sky = 0.0;
            fog.colour = dome.lower_sky;
        }
        // In deferred mode the distant haze takes its colour from the sky; only thick fog shows
        // the weather's.
        if self.deferred && !self.conditions.silver_lining {
            let sky = sky_fog(&self.sky, self.time).colour;
            fog.colour = haze(sky, dome.upper_sky, fog.colour, in_sky);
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
            // ASSUMPTION(Q120): below the dome's rim, the horizon's colour.
            background: std::array::from_fn(|i| {
                dome.lower_sky[i] + (fog.colour[i] - dome.lower_sky[i]) * in_sky
            }),
            fog_colour: fog.colour,
            fog_density: if depth > 0.0 { 1.0 / depth } else { 0.0 },
            night: is_night(&self.sky, self.time),
            sky: Some(self.sky_of(&dome, in_sky)),
        }
    }

    fn sky_of(&self, lit: &Lighting, fog_amount: f32) -> Sky {
        Sky {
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
    fn haze_goes_from_the_skys_colour_to_the_weathers() {
        let (sky, upper, weather) = ([1.0, 0.5, 0.0], [0.5; 3], [0.25; 3]);
        assert_eq!(haze(sky, upper, weather, 0.0), [0.5, 0.25, 0.0]);
        assert_eq!(haze(sky, upper, weather, 1.0), [0.25; 3]);
    }
}

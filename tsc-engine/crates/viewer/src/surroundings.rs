//! The route's sky and weather: what gets lit how, as the clock runs.

use assets::Library;
use environment::{Conditions, Levels, WeatherController, is_night, light, sky_fog};
use glam::Vec3;
use render::{Environment, Light};
use saves::Archive;
use world::{
    BlueprintId, RouteProperties, ScenarioProperties, SkyBlueprint, WeatherBlueprint,
    WeatherExtension,
};

/// The core set's blueprints, used where a route or scenario names none.
const CORE: &str = "Kuju/RailSimulatorCore";

/// Spring, summer, autumn and winter.
const SUMMER: usize = 1;

pub struct Surroundings {
    skies: [Option<BlueprintId>; 4],
    route_weather: Option<BlueprintId>,
    sky: SkyBlueprint,
    weather: WeatherController,
    season: usize,
    time: f32,
    conditions: Conditions,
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
        };
        new.load(library, None, None, time);
        new
    }

    /// Takes the season and weather of a scenario, which starts now.
    pub fn start_scenario(&mut self, library: &Library, scenario: &ScenarioProperties) {
        self.season = match scenario.season.as_str() {
            "SEASON_SPRING" => 0,
            "SEASON_AUTUMN" => 2,
            "SEASON_WINTER" => 3,
            _ => SUMMER,
        };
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
        self.weather = WeatherController::new(weather, extension, time);
        self.update(time);
    }

    /// Moves on to `time`, seconds since midnight.
    pub fn update(&mut self, time: f32) {
        self.time = time.rem_euclid(86400.0);
        self.conditions = self
            .weather
            .update(self.time, sky_fog(&self.sky, self.time));
    }

    /// Saves how far the weather has got, or puts it back.
    pub fn keep(&mut self, archive: &mut Archive) {
        archive.section("weather", |archive| self.weather.keep(archive));
        self.update(self.time);
    }

    /// `SetCurrentWeatherEventChain`.
    pub fn set_chain(&mut self, name: &str) {
        self.weather.set_chain(name, self.time);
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
        let lit = light(
            &self.sky,
            self.time,
            self.conditions.darkening,
            Levels::default(),
        );
        let mut fog = self.conditions.fog;
        if self.conditions.fog_takes_ambient {
            fog.colour = std::array::from_fn(|i| fog.colour[i] * lit.ambient[i]);
        }
        // The air thickens exponentially, by 1 / (end − start) per metre (Q71).
        let depth = fog.end - fog.start;
        // Only fog that ends within a kilometre reaches into the sky.
        let near = ((1000.0 - fog.end) / 1000.0).clamp(0.0, 1.0);
        let in_sky = (near * near * (3.0 + 2.0 * near)).min(1.0);
        Environment {
            light: Light {
                towards: Vec3::from(lit.main.towards),
                colour: lit.main.colour,
            },
            ambient: lit.ambient,
            // There is no sky dome yet: the horizon's colour all round.
            background: std::array::from_fn(|i| {
                lit.lower_sky[i] + (fog.colour[i] - lit.lower_sky[i]) * in_sky
            }),
            fog_colour: fog.colour,
            fog_density: if depth > 0.0 { 1.0 / depth } else { 0.0 },
            night: is_night(&self.sky, self.time),
        }
    }
}

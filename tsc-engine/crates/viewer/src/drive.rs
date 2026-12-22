//! A player's hands on a train: the levers, and the physics that answers them.

use std::cell::{Ref, RefCell, RefMut};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use assets::Library;
use controls::ControlSet;
use glam::Mat3;
use physics::{Car, Consist, Controls, Curve, Diesel, Electric, Engine, Resistance};
use script::{
    Callback, Message, RestrictiveSignal, ScenarioState, ScriptHost, ScriptId, ScriptKind,
    SignalsNear, TrackProfile, Value, VehicleObject,
};
use signalling::{PlacedSound, Restrictive};
use winit::keyboard::KeyCode;
use world::{
    Action, CabCamera, EngineSimBlueprint, Guid, InputMapper, Modifiers, Traction,
    VehicleBlueprint, read_curve,
};

use crate::animate::{Animator, Update};
use crate::audio::{Audio, AudioVehicle, Under};
use crate::cab_input::CabInput;
use crate::hud::{Lever, Reading};
use crate::loader::Result;
use crate::placed_sound::Cycle;

const DOORS: [&str; 2] = ["DoorsOpenCloseRight", "DoorsOpenCloseLeft"];

/// A reading of the instruments.
pub struct Gauges {
    /// Metres per second.
    pub speed: f64,
    pub throttle: f32,
    pub reverser: f32,
    /// Fraction of the most the engine can pull.
    pub effort: f32,
    /// Metres per second squared.
    pub acceleration: f64,
}

/// One vehicle of a train to drive.
pub struct Vehicle {
    /// Its blueprint file.
    pub blueprint: std::path::PathBuf,
    /// Faces the back of the train.
    pub flipped: bool,
    /// The running number to give it; `None` for one from its numbering list.
    pub number: Option<String>,
}

/// The notches the `EmergencyBrake` button moves a brake lever to, the first one it has
/// (IDA 0x180bfa520).
const EMERGENCY_NOTCHES: [&str; 9] = [
    "Emergency",
    "Apply",
    "GraduatedSelfLapLimited",
    "GraduatedSelfLapLimitedHolding",
    "GraduatedSelfLapLimitedKeepPressure",
    "GraduatedSelfLap",
    "EPApply",
    "Direct",
    "ContinuousService",
];

/// The unit a brake pressure comes in: psi from air brakes, inches of mercury from vacuum.
#[derive(Clone, Copy)]
enum Units {
    Psi,
    Inches,
}

/// Writes a gauge in each of the units a cab may have a control for: `<name>PSI`, `<name>BAR`
/// and `<name>INCHES` (IDA 0x180bef8d0).
// ASSUMPTION(Q68): a vacuum pressure in `PSI` and `BAR` is the inches of mercury converted.
fn apply_pressure(controls: &mut ControlSet, name: &str, value: f32, units: Units) {
    const PSI_PER_INCH: f32 = 0.491_154;
    let psi = match units {
        Units::Psi => value,
        Units::Inches => value * PSI_PER_INCH,
    };
    let mut apply = |suffix: &str, value: f32| {
        let control = format!("{name}{suffix}");
        if controls.exists(&control) {
            controls.apply(&control, value);
        }
    };
    apply("PSI", psi);
    apply("BAR", psi * physics::BAR_PER_PSI);
    apply(
        "INCHES",
        match units {
            Units::Inches => value,
            Units::Psi => psi / PSI_PER_INCH,
        },
    );
}

/// The difficulty the player drives at: Expert, so every lever and its keys work.
pub(crate) const LEVEL: controls::Difficulty = controls::Difficulty::Expert;

/// The most script messages (`Print`, errors) shown in all.
const LOG_LIMIT: usize = 200;

/// The distances of each vehicle's front and rear on a [`TrackProfile`].
pub type Places = Vec<(f32, f32)>;

/// Seconds the driver has to acknowledge an AWS warning.
const AWS_TIME: f32 = 3.7;

/// Where the built-in AWS is.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Aws {
    Idle,
    /// Seconds left to acknowledge.
    Warning(f32),
    /// Time ran out: the emergency brake stays on until reset.
    Braking,
}

impl Aws {
    /// One frame: a reset ends it; else the time runs down and, out, the brake stays on.
    fn step(self, seconds: f32, reset: bool) -> Self {
        match self {
            Self::Idle => Self::Idle,
            _ if reset => Self::Idle,
            Self::Warning(left) if left - seconds > 0.0 => Self::Warning(left - seconds),
            Self::Warning(_) | Self::Braking => Self::Braking,
        }
    }
}

pub struct Drive {
    aws: Aws,
    consist: Consist,
    /// The driven vehicle: its levers, and what its scripts see and set.
    vehicle: Rc<RefCell<VehicleObject>>,
    /// Every vehicle's scripted half, front to back.
    fleet: Vec<Rc<RefCell<VehicleObject>>>,
    /// Which vehicle each script belongs to, for messages along the train.
    owners: HashMap<ScriptId, usize>,
    /// Which vehicles face the back of the train.
    flipped: Vec<bool>,
    host: ScriptHost,
    /// What the scripts' scenario and global calls see.
    scenario: Rc<RefCell<ScenarioState>>,
    /// The driven vehicle has a script that handles its levers; otherwise the engine does it.
    scripted: bool,
    /// The scenario's own script is loaded.
    scenario_script: bool,
    logged: usize,
    /// The lever the throttle keys move: the combined throttle and brake if the vehicle has
    /// one, else the throttle. `None` if it has neither.
    power: Option<&'static str>,
    /// The separate train brake lever, when there is no combined one.
    brake: Option<&'static str>,
    /// What the keys do, from the vehicle's input mapper for the difficulty level.
    mapper: Option<InputMapper>,
    /// Where the driver sits, when the driven vehicle has a cab.
    cab: Option<CabCamera>,
    /// The file of the cab's inside, which is drawn instead of the outside when looking from
    /// the driver's seat.
    cab_model: Option<std::path::PathBuf>,
    /// The couplers of the first vehicle to those of the last, metres (`GetConsistLength`).
    length: f32,
    /// Each vehicle's animations, front to back.
    animators: Vec<Animator>,
    /// What changed on each vehicle's model, not yet taken by [`take_updates`](Self::take_updates).
    updates: Vec<(usize, Update)>,
    /// What the train sounds like, if it has sounds and a way to play them.
    audio: Option<Audio>,
    /// Each vehicle's right, up and forward in the world.
    axes: Vec<Mat3>,
    /// The slope under each bogie of each vehicle, if the route knows them.
    bogie_slopes: Option<Vec<Vec<f32>>>,
    /// Which vehicle is driven.
    driver: usize,
    /// The power asked for at the last step, for cancelling the dynamic brake.
    last_throttle: f32,
    /// The mouse's hold on the driven vehicle's cab.
    cab_input: CabInput,
    /// Whether the driven vehicle's scripts were last told the camera is in its cab.
    camera_in_cab: bool,
    /// The line, for the scripts, and each vehicle's front and rear on it.
    line: Option<(Rc<TrackProfile>, Places)>,
}

impl Drive {
    /// A train of one vehicle, from its blueprint file.
    pub fn open(library: &Arc<Library>, path: &Path, throttle: f32) -> Result<Self> {
        let vehicle = Vehicle {
            blueprint: path.to_owned(),
            flipped: false,
            number: None,
        };
        Self::open_consist(library, &[vehicle], 0, throttle)
    }

    /// A train of these vehicles, front to back, driven from the one at `driver`.
    pub fn open_consist(
        library: &Arc<Library>,
        vehicles: &[Vehicle],
        driver: usize,
        throttle: f32,
    ) -> Result<Self> {
        let mut cars = Vec::new();
        let mut opened = Vec::new();
        let driver = driver.min(vehicles.len().saturating_sub(1));
        for vehicle in vehicles {
            let (mut car, blueprint, sim_script) = open_car(library, &vehicle.blueprint)?;
            car.reversed = vehicle.flipped;
            cars.push(car);
            opened.push((blueprint, sim_script));
        }
        let blueprint = opened
            .get(driver)
            .ok_or("a train needs a vehicle")?
            .0
            .clone();
        let mapper = find_mapper(library, &vehicles[driver].blueprint, &blueprint.mappers);
        println!(
            "keys: {}",
            mapper
                .as_ref()
                .map_or("no input mapper found", |m| m.name.as_str())
        );
        println!(
            "driving {} vehicles of {:.0} t, {} with an engine",
            cars.len(),
            cars.iter().map(|car| car.mass).sum::<f32>(),
            cars.iter().filter(|car| car.engine.is_some()).count(),
        );
        let length = opened
            .iter()
            .map(|(blueprint, _)| (blueprint.front_pivot - blueprint.back_pivot).abs())
            .sum();
        let cab = blueprint.cab_camera.as_ref().and_then(|id| {
            let bytes = library.read_blueprint(&id.provider, &id.product, &id.path)?;
            bytes
                .map_err(|e| e.to_string())
                .and_then(|bytes| CabCamera::read(&bytes).map_err(|e| e.to_string()))
                .map(|camera| camera.shifted(blueprint.collision_centre_x))
                .map_err(|error| eprintln!("{}: {error}", id.path))
                .ok()
        });
        let cab_model = library
            .find_model(&blueprint.cab_interior)
            .map(|(path, _)| path);
        println!(
            "cab: {} at {:?}",
            cab_model
                .as_ref()
                .map_or("no model".into(), |p| p.display().to_string()),
            cab.map(|cab| cab.offset),
        );
        let mut controls = ControlSet::new(blueprint.controls.clone());
        controls.set_level(LEVEL);
        let (power, brake) = if controls.exists("ThrottleAndBrake") {
            (Some("ThrottleAndBrake"), None)
        } else {
            (
                controls
                    .exists("Regulator")
                    .then_some("Regulator")
                    .or_else(|| {
                        controls
                            .exists("CombinedThrottleBrake")
                            .then_some("CombinedThrottleBrake")
                    }),
                controls
                    .exists("TrainBrakeControl")
                    .then_some("TrainBrakeControl"),
            )
        };
        if power == Some("CombinedThrottleBrake") {
            controls.set_combined_throttle(throttle);
        } else if let Some(power) = power {
            controls.set_value(power, throttle);
        }
        controls.set_value("Reverser", 1.0);
        println!(
            "controls: {} ({} with a lever); throttle keys move {}, brake keys move {}",
            controls.names().count(),
            controls
                .names()
                .filter(|name| controls.setting(name).is_some_and(|s| !s.levers.is_empty()))
                .count(),
            power.unwrap_or("nothing"),
            brake.or(power).unwrap_or("nothing"),
        );
        let mut vehicle = VehicleObject::new(controls);
        // Every vehicle of the player's consist answers `GetIsPlayer` with 1 (IDA: the flag is the
        // consist's); only the driven engine holds the key.
        vehicle.state.is_player = true;
        vehicle.state.has_key = true;
        let vehicle = vehicle.into_ref();
        let reader = library.clone();
        let scenario = ScenarioState::new().into_ref();
        let mut host = ScriptHost::new(scenario.clone(), move |path| {
            reader.read(&in_assets(path))?.ok()
        });
        // The game's own `io.open` reads loose files only, from its folder.
        let finder = library.clone();
        host.set_file_finder(move |path| finder.find(&in_assets(path)));
        let mut fleet = Vec::new();
        let mut owners = HashMap::new();
        let mut animators = Vec::new();
        let mut scripted = false;
        let mut numbering_usage = HashMap::new();
        let mut number_seed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .subsec_nanos();
        let objects: Vec<_> = opened
            .iter()
            .enumerate()
            .map(|(index, (blueprint, _))| {
                if index == driver {
                    return vehicle.clone();
                }
                let mut other = VehicleObject::new(ControlSet::new(blueprint.controls.clone()));
                other.state.is_player = true;
                other.into_ref()
            })
            .collect();
        // Before the scripts, which may send messages along the train as they start.
        host.set_consist(
            objects
                .iter()
                .zip(vehicles)
                .map(|(object, vehicle)| (object.clone() as script::ObjectRef, vehicle.flipped)),
        );
        for (index, ((blueprint, sim_script), object)) in opened.iter().zip(objects).enumerate() {
            // The game randomly chooses among the least-used numbers in a shared CSV list.
            let number = vehicles[index].number.clone().or_else(|| {
                vehicle_number(
                    library,
                    &blueprint.numbering_list,
                    &mut numbering_usage,
                    &mut number_seed,
                )
            });
            if let Some(number) = number {
                println!("vehicle {index}: RV number {number}");
                object.borrow_mut().rv_number = number;
            }
            // Before the scripts, which may move the animations as they start.
            animators.push(Animator::new(
                library,
                &blueprint.animations,
                wheels_of(library, blueprint),
                &mut object.borrow_mut(),
            ));
            object.borrow_mut().child_names = child_names(library, &vehicles[index].blueprint);
            add_cab_parts(
                library,
                &vehicles[index].blueprint,
                &mut object.borrow_mut(),
            );
            fleet.push(object.clone());
            object.borrow_mut().state.is_engine = cars[index].engine.is_some();
            let mut load = |name: &str, kind| match host.load_path(name, kind, Some(object.clone()))
            {
                Ok(id) => {
                    println!("vehicle {index}: {}", host.name(id));
                    owners.insert(id, index);
                    true
                }
                Err(error) => {
                    eprintln!("script: {error}");
                    false
                }
            };
            let ok = blueprint
                .script
                .as_deref()
                .is_some_and(|name| load(name, ScriptKind::Engine));
            if let Some(name) = sim_script {
                load(name, ScriptKind::EngineSim);
            }
            if index == driver {
                scripted = ok;
            }
        }
        println!(
            "{} scripts loaded; the driven vehicle's {}",
            host.len(),
            if scripted {
                "has one"
            } else {
                "has none, so the engine moves its levers"
            }
        );
        let count = fleet.len();
        let audio = Audio::open(
            library,
            &vehicles
                .iter()
                .zip(&opened)
                .map(|(vehicle, (blueprint, _))| AudioVehicle {
                    path: &vehicle.blueprint,
                    blueprint,
                    flipped: vehicle.flipped,
                })
                .collect::<Vec<_>>(),
            blueprint.cab_occlusion.as_ref(),
        );
        let cab_input = CabInput::new(blueprint.cab_elements.clone());
        let drive = Self {
            consist: {
                let mut consist = Consist::new(cars);
                consist.driver = driver;
                consist
            },
            vehicle,
            fleet,
            owners,
            flipped: vehicles.iter().map(|vehicle| vehicle.flipped).collect(),
            host,
            scripted,
            scenario_script: false,
            logged: 0,
            power,
            brake,
            mapper,
            cab,
            cab_model,
            length,
            animators,
            updates: Vec::new(),
            audio,
            scenario,
            axes: vec![Mat3::IDENTITY; count],
            bogie_slopes: None,
            aws: Aws::Idle,
            driver,
            cab_input,
            last_throttle: 0.0,
            camera_in_cab: false,
            line: None,
        };
        Ok(drive)
    }

    /// Loads the `ScenarioScript` of the scenario in `folder`, if it has one. Its
    /// `PlayerEngine` is the driven vehicle.
    pub fn load_scenario_script(&mut self, folder: &Path) {
        let found = ["out", "luac", "lua"].iter().find_map(|extension| {
            let path = folder.join(format!("ScenarioScript.{extension}"));
            Some((assets::read_file(&path).ok()?, path))
        });
        let Some((bytes, path)) = found else {
            return;
        };
        let mut scenario = self.scenario.borrow_mut();
        // Scripts name the player's vehicles by their running numbers too. The scenario's
        // other trains are not simulated.
        for object in &self.fleet {
            let number = object.borrow().rv_number.clone();
            if !number.is_empty() {
                scenario.add_number(&number, object.clone());
            }
        }
        let player: script::ObjectRef = self.vehicle.clone();
        scenario.add_object("PlayerEngine", player);
        drop(scenario);
        let name = path.display().to_string();
        match self.host.load(&name, &bytes, ScriptKind::Scenario, None) {
            Ok(_) => {
                println!("scenario script: {name}");
                self.scenario_script = true;
                self.show_log();
            }
            Err(error) => eprintln!("script: {error}"),
        }
    }

    /// The messages the scenario's script has shown since the last call.
    pub fn take_messages(&mut self) -> Vec<Message> {
        std::mem::take(&mut self.scenario.borrow_mut().messages)
    }

    /// Has the scenario script's `OnEvent(name)` called.
    pub fn raise_event(&mut self, name: &str) {
        self.scenario.borrow_mut().raise(name);
    }

    /// Whether a door is open; `None` if the driver has no door control.
    pub fn doors_open(&self) -> Option<bool> {
        let controls = self.controls();
        DOORS
            .into_iter()
            .filter_map(|name| controls.value(name))
            .map(|value| value > 0.5)
            .reduce(|a, b| a || b)
    }

    /// The key that works the doors.
    pub fn door_key(&self) -> Option<&str> {
        let entries = &self.mapper.as_ref()?.entries;
        DOORS.into_iter().find_map(|door| {
            let entry = entries.iter().find(|entry| entry.control == door)?;
            Some(entry.button.trim_start_matches("Button_"))
        })
    }

    pub fn controls(&self) -> Ref<'_, ControlSet> {
        Ref::map(self.vehicle.borrow(), |vehicle| &vehicle.controls)
    }

    fn controls_mut(&self) -> RefMut<'_, ControlSet> {
        RefMut::map(self.vehicle.borrow_mut(), |vehicle| &mut vehicle.controls)
    }

    /// The model of the cab's inside, if the vehicle has one that is installed.
    pub fn cab_model(&self) -> Option<&Path> {
        self.cab_model.as_deref()
    }

    /// Where the driver sits in the driven vehicle.
    pub fn cab(&self) -> Option<CabCamera> {
        self.cab
    }

    /// A key goes down: every mapper entry for it with these modifiers acts on its control.
    /// Holding a lever key sends the lever to its end; letting go ([`Self::key_up`]) lets it
    /// settle (spec: controls, rules 3 and 9).
    pub fn key(&mut self, key: KeyCode, modifiers: Modifiers) {
        self.press_or_release(key, modifiers, true);
    }

    /// A key comes up. The stop actions go out whatever the modifiers now are, so a lever never
    /// stays held because shift was let go first.
    pub fn key_up(&mut self, key: KeyCode) {
        self.press_or_release(key, Modifiers::default(), false);
    }

    fn press_or_release(&mut self, key: KeyCode, modifiers: Modifiers, pressed: bool) {
        let (Some(button), Some(mapper)) = (button_name(key), &self.mapper) else {
            return;
        };
        let acts: Vec<_> = mapper
            .entries
            .iter()
            .filter(|entry| entry.button == button && entry.on_press == pressed)
            .filter(|entry| {
                let stop = matches!(entry.action, Action::IncreaseStop | Action::DecreaseStop);
                stop || entry.modifiers == modifiers
            })
            .map(|entry| (entry.action, entry.control.clone()))
            .collect();
        for (action, control) in acts {
            // The player may not move a locked control, nor one with no lever at this level.
            if !self.vehicle.borrow().player_may_use(&control) {
                continue;
            }
            let mut controls = self.controls_mut();
            match action {
                Action::IncreaseStart => {
                    controls.hold(&control, 1.0);
                }
                Action::DecreaseStart => {
                    controls.hold(&control, -1.0);
                }
                Action::IncreaseStop | Action::DecreaseStop => controls.release(&control),
                Action::Toggle => controls.toggle(&control),
            }
        }
    }

    /// The left button goes down in the cab, at `at` (0 to 1 from the bottom left), pointing at
    /// `node` of the cab model. Whether the click was the cab's.
    pub fn cab_press(&mut self, node: Option<&str>, at: [f32; 2]) -> bool {
        self.cab_input
            .press(node, at, &mut self.vehicle.borrow_mut())
    }

    /// The mouse moves to `at` while something in the cab is held.
    pub fn cab_drag(&mut self, at: [f32; 2]) {
        self.cab_input.drag(at, &mut self.vehicle.borrow_mut());
    }

    /// The left button comes up.
    pub fn cab_release(&mut self) {
        self.cab_input.release(&mut self.vehicle.borrow_mut());
    }

    /// Whether the mouse holds something in the cab.
    pub fn cab_grabbed(&self) -> bool {
        self.cab_input.grabbed()
    }

    /// The tooltip for `node` of the cab model.
    pub fn cab_hover(&self, node: &str) -> Option<&str> {
        self.cab_input.hover(node, &self.controls())
    }

    /// The driver's throttle, 0 to 1, from the browser panel.
    /// Sets a control of the driven vehicle, as a script would.
    pub fn set_control(&mut self, name: &str, value: f32) {
        self.controls_mut().set_value(name, value);
    }

    /// The slope under each bogie of each vehicle, rise per metre in the direction the train
    /// runs. Without it every bogie has the `advance` slope.
    pub fn set_bogie_slopes(&mut self, slopes: Vec<Vec<f32>>) {
        self.bogie_slopes = Some(slopes);
    }

    /// Updates a vehicle's world position, for script calls such as `getNearPosition` and for
    /// its sounds, and which way its axes point.
    pub fn set_place(&mut self, vehicle: usize, position: [f32; 3], axes: Mat3) {
        if let Some(facing) = self.axes.get_mut(vehicle) {
            *facing = axes;
        }
        if let Some(object) = self.fleet.get(vehicle) {
            object.borrow_mut().position = position;
        }
    }

    /// The latest `SetText` values sent by scripts, indexed by vehicle, child, and texture set.
    pub fn texts(&self, vehicle: usize) -> HashMap<(String, i32), String> {
        self.fleet
            .get(vehicle)
            .map(|object| object.borrow().texts.clone())
            .unwrap_or_default()
    }

    /// Whether the driver's vehicle faces the rear of the train.
    pub fn driver_turned(&self) -> bool {
        self.flipped.get(self.driver) == Some(&true)
    }

    /// What the instruments show.
    pub fn gauges(&self) -> Gauges {
        let levers = Controls::read(&self.controls());
        Gauges {
            speed: self.consist.speed(),
            throttle: levers.throttle,
            reverser: levers.reverser,
            effort: self.consist.effort(),
            acceleration: self.consist.acceleration(),
        }
    }

    /// Tells the scripts and the sounds the time of day (seconds), the season and the weather.
    /// Returns the weather event chain a script has asked for since the last call.
    pub fn set_surroundings(
        &mut self,
        time: f64,
        season: i32,
        weather: &environment::Conditions,
    ) -> Option<String> {
        if let Some(audio) = &mut self.audio {
            audio.set_surroundings(time, season, weather.weather_type as i32);
        }
        let mut scenario = self.scenario.borrow_mut();
        scenario.time_of_day = time.rem_euclid(86400.0);
        scenario.season = season;
        scenario.weather.precipitation_type = weather.precipitation_type;
        scenario.weather.density = weather.precipitation_density;
        scenario.weather.speed = weather.precipitation_speed;
        scenario.weather.chain_request.take()
    }

    /// Runs the physics and returns how far the train went along its way, metres.
    /// `slope` is the rise per metre in the direction it faces.
    pub fn advance(&mut self, seconds: f64, slope: f32) -> f64 {
        self.cab_input.step(seconds);
        self.tell_scripts(slope);
        if self.scripted || self.scenario_script {
            self.host.frame(seconds);
            self.show_log();
        }
        // The host moves the levers of every vehicle that has a script of any kind.
        if !(self.scripted
            || self.scenario_script && self.owners.values().any(|&i| i == self.driver))
        {
            // The engine reads `Regulator` or `CombinedThrottleBrake` and nothing else: a lever
            // that only a script turns into power (`ThrottleAndBrake`) gives none without one.
            self.controls_mut().update(seconds);
        }
        self.update_aws(seconds);
        self.work_brake_controls();
        self.apply_to_consist();
        self.apply_brake_failures();
        let levers = Controls::read(&self.controls());
        let moved = match &self.bogie_slopes {
            Some(slopes) => self.consist.advance_by_bogie(seconds, levers, slopes),
            None => self.consist.advance(seconds, levers, slope),
        };
        self.show_brake_gauges();
        self.animate(seconds as f32, moved);
        if let Some(audio) = &mut self.audio {
            audio.feed(seconds, self.consist.speed() as f32);
        }
        moved
    }

    /// Plays the train's sounds as heard from the camera, which may be in the driver's cab.
    pub fn listen(&mut self, camera: &render::Camera, in_cab: bool) {
        self.tell_camera(in_cab);
        if let Some(audio) = &mut self.audio {
            let objects: Vec<_> = self.fleet.iter().map(|object| object.borrow()).collect();
            let vehicles: Vec<_> = objects
                .iter()
                .map(|object| &**object)
                .zip(self.axes.iter().copied())
                .collect();
            audio.listen(camera, in_cab.then_some(self.driver), &vehicles);
        }
    }

    /// The couplers of the first vehicle to those of the last, metres.
    pub fn length(&self) -> f32 {
        self.length
    }

    /// Metres from the front of the train to each bogie that makes a sound.
    pub fn bogie_places(&self) -> &[f32] {
        self.audio.as_ref().map_or(&[], Audio::bogie_places)
    }

    /// Sounds by the line, heard with the train's: those of a scenery `tile`, or with `None`
    /// those of the objects scripts run.
    pub fn place_sounds<'a>(
        &mut self,
        library: &Library,
        tile: Option<[i32; 2]>,
        sounds: impl Iterator<Item = (&'a PlacedSound, Option<Cycle>)>,
    ) {
        if let Some(audio) = &mut self.audio {
            audio.place(library, tile, sounds);
        }
    }

    /// Drops the sounds of the scenery tiles that are not ones to `keep`.
    pub fn keep_sound_tiles(&mut self, keep: impl Fn([i32; 2]) -> bool) {
        if let Some(audio) = &mut self.audio {
            audio.keep_tiles(keep);
        }
    }

    pub fn set_parameter(&mut self, object: Guid, child: &str, name: &str, value: f32) {
        if let Some(audio) = &mut self.audio {
            audio.set_parameter(object, child, name, value);
        }
    }

    /// What the track under the train is like, for its sounds.
    pub fn set_track(&mut self, under: Under) {
        if let Some(audio) = &mut self.audio {
            audio.set_track(under);
        }
    }

    /// What the scripts' scenario and global calls see, for the signal scripts to share.
    pub fn scenario(&self) -> Rc<RefCell<ScenarioState>> {
        self.scenario.clone()
    }

    /// The signals on the line that show warning or stop: how far each is ahead of the front
    /// of the train, or behind its rear. `train` as for [`set_line`](Self::set_line).
    pub fn set_signals(
        &mut self,
        ahead: &[Restrictive],
        behind: &[Restrictive],
        (back, front): (f32, f32),
    ) {
        let at = |signal: &Restrictive, at: f32| RestrictiveSignal {
            at,
            state: signal.state,
            map_pro_state: signal.map_pro_state,
        };
        let near = Rc::new(SignalsNear {
            forwards: ahead.iter().map(|s| at(s, front + s.distance)).collect(),
            backwards: behind.iter().map(|s| at(s, back - s.distance)).collect(),
        });
        for object in &self.fleet {
            object.borrow_mut().state.signals = near.clone();
        }
    }

    /// A signal's `SendConsistMessage`. The game reads the number: 15 is for the scripts'
    /// `OnCustomSignalMessage`, 11 the built-in AWS; the others are its own safety systems
    /// (spec: `signalling.md`).
    pub fn signal_message(&mut self, message: i32, argument: &str) {
        match message {
            15 => {
                let heard = Callback::new("OnCustomSignalMessage", vec![Value::str(argument)]);
                for object in &self.fleet {
                    if object.borrow().state.is_engine {
                        let object: script::ObjectRef = object.clone();
                        self.host.deliver_to_object(&object, &heard);
                    }
                }
                self.show_log();
            }
            // The built-in AWS (`cEngine::vf10`): nothing without an `AWSReset` control. A warning
            // starts a 3.7 s timer that the driver stops with `AWSReset`.
            // ASSUMPTION(Q86): the game's global mode, which has to be 2 for this and for TPWS,
            // is taken as true; its meaning is not known.
            11 => {
                let mut controls = self.controls_mut();
                if !controls.exists("AWSReset") {
                    return;
                }
                controls.set_value("AWS", 0.0);
                controls.set_value("AWSReset", 0.0);
                if argument == "clear" {
                    if let Some(value) = controls.value("AWSClearCount") {
                        controls.set_value("AWSClearCount", value + 1.0);
                    }
                } else {
                    controls.set_value("AWSWarnCount", 1.0);
                    drop(controls);
                    self.aws = Aws::Warning(AWS_TIME);
                }
            }
            // TPWS (`cEngine::vf11`): these two arguments brake in emergency.
            12 if matches!(argument, "blocked" | "overspeed2") => {
                self.controls_mut().set_value("EmergencyBrake", 1.0);
            }
            _ => {}
        }
    }

    /// The line as it is now. `places` are the front and rear of each vehicle on it, and
    /// `train` the stretch the whole train covers, whose lowest limit is the current one.
    // The lowest limit anywhere under the train (spec: track, rule 2a).
    pub fn set_line(&mut self, profile: Rc<TrackProfile>, places: Places, train: (f32, f32)) {
        let (back, front) = train;
        let under = profile
            .limits
            .iter()
            .filter(|&&(from, _)| back < from && from <= front)
            .filter_map(|&(_, limit)| limit);
        let limit = under.chain(profile.limit_at(back)).reduce(f32::min);
        for object in &self.fleet {
            object.borrow_mut().state.track_speed_limit = limit;
        }
        self.line = Some((profile, places));
    }

    /// Tells the driven vehicle's scripts when the camera comes into its cab or goes out
    /// (IDA `cControlContainer::vf3_o56` 0x180baa680): `OnCameraEnter(cab end, passenger view)`
    /// and `OnCameraLeave()`. The cab end is the one `cConsist::MovedToCab` gave the vehicle: 1
    /// for the A end, 2 for the B end (0 on the other vehicles). Scripts such as the Class 156's
    /// set `InCab` here, and its sounds choose cab or outside samples by it.
    // ASSUMPTION(Q57): only the cab and passenger cameras raise these, and the viewer always
    // drives from the A end.
    fn tell_camera(&mut self, in_cab: bool) {
        if in_cab == self.camera_in_cab {
            return;
        }
        self.camera_in_cab = in_cab;
        let callback = if in_cab {
            Callback::new("OnCameraEnter", vec![Value::Num(1.0), Value::Num(0.0)])
        } else {
            Callback::new("OnCameraLeave", vec![])
        };
        let target: script::ObjectRef = self.vehicle.clone();
        self.host.deliver_to_object(&target, &callback);
    }

    /// Moves every vehicle's animations on, and notes what that changed.
    fn animate(&mut self, seconds: f32, moved: f64) {
        for (index, (animator, object)) in self.animators.iter_mut().zip(&self.fleet).enumerate() {
            let update = animator.step(seconds, moved, LEVEL, &mut object.borrow_mut());
            if !update.is_empty() {
                self.updates.push((index, update));
            }
        }
    }

    /// What changed on the vehicles' models since the last call, as (vehicle, change) in order.
    /// Poses and visibility are for the vehicle's model, and for the cab if it is the driven one.
    pub fn take_updates(&mut self) -> Vec<(usize, Update)> {
        std::mem::take(&mut self.updates)
    }

    /// Writes the brake gauges into the driven vehicle's controls, where the cab scripts read
    /// them. The game fills in one vehicle's only (capture of 2026-12-20).
    fn show_brake_gauges(&mut self) {
        let driver = self.driver;
        let consist = &self.consist;
        let pipes = consist.pipes(driver);
        let gear = consist.cars.get(driver).and_then(|c| c.brake_gear.as_ref());
        let vacuum = gear.is_some_and(|gear| gear.air.is_none() || !gear.use_air);
        let air_gauges = [
            ("BrakePipePressure", pipes.air),
            ("AirBrakePipePressure", pipes.air),
            ("EqReservoirPressure", pipes.air),
            ("MainReservoirPressure", consist.reservoir()),
            ("LocoBrakeCylinderPressure", consist.loco_cylinder(driver)),
        ];
        let cylinder = consist.cylinder(driver);
        let vacuum_pipe = gear
            .and_then(|gear| gear.vacuum.as_ref())
            .map(|unit| unit.state.pipe);
        let mut object = self.vehicle.borrow_mut();
        let controls = &mut object.controls;
        for (name, psi) in air_gauges {
            apply_pressure(controls, name, psi, Units::Psi);
        }
        let units = if vacuum { Units::Inches } else { Units::Psi };
        apply_pressure(controls, "TrainBrakeCylinderPressure", cylinder, units);
        if let Some(pipe) = vacuum_pipe {
            apply_pressure(controls, "VacuumBrakePipePressure", pipe, Units::Inches);
        }
        if vacuum {
            apply_pressure(
                controls,
                "VacuumBrakeChamberPressure",
                cylinder,
                Units::Inches,
            );
        }
    }

    /// The AWS timer (`cEngine::UpdateAWSTimer`): the driver's `AWSReset` clears the warning,
    /// otherwise when `AWS_TIME` has run out the `EmergencyBrake` is held on until it does.
    fn update_aws(&mut self, seconds: f64) {
        if self.aws == Aws::Idle {
            return;
        }
        let reset = self.controls().value("AWSReset").is_some_and(|v| v > 0.0);
        self.aws = self.aws.step(seconds as f32, reset);
        let mut controls = self.controls_mut();
        match self.aws {
            Aws::Idle if reset => {
                for name in ["AWS", "AWSReset", "AWSWarnCount"] {
                    controls.set_value(name, 0.0);
                }
            }
            Aws::Braking => controls.set_value("EmergencyBrake", 1.0),
            _ => {}
        }
    }

    /// What the engine does with the brake controls before they are read: the `EmergencyBrake`
    /// and `EmergencyStopReset` buttons, and power cancelling the dynamic brake while the loco
    /// brake is on (IDA 0x180bfcda0, 0x180bff7b0).
    fn work_brake_controls(&mut self) {
        let mut object = self.vehicle.borrow_mut();
        let controls = &mut object.controls;
        if controls.value("EmergencyBrake").is_some_and(|v| v > 0.0) {
            for name in ["TrainBrakeControl", "CombinedThrottleBrake"] {
                let target = controls.setting(name).and_then(|setting| {
                    EMERGENCY_NOTCHES
                        .iter()
                        .find_map(|notch| setting.notch_value(notch, 1.0))
                });
                if let Some(target) = target {
                    controls.set_value(name, target);
                }
            }
        }
        if controls
            .value("EmergencyStopReset")
            .is_some_and(|v| v > 0.0)
        {
            controls.set_value("EmergencyStopReset", 0.0);
            if !controls.set_combined_throttle(0.0) {
                controls.set_value("Regulator", 0.0);
                controls.set_value("TrainBrakeControl", 0.0);
            }
        }
        let throttle = controls.throttle_fraction();
        let loco_brake = controls.value("EngineBrakeControl").unwrap_or(0.0);
        let diesel = self
            .consist
            .cars
            .get(self.driver)
            .is_some_and(|car| matches!(car.engine, Some(Engine::Diesel(_))));
        if diesel && loco_brake > 0.0 && (throttle != self.last_throttle || throttle > 0.0) {
            controls.set_value("DynamicBrake", 0.0);
        }
        self.last_throttle = throttle;
    }

    /// Passes the failure values a script set with `SetBrakeFailureValue` to the train brakes.
    fn apply_brake_failures(&mut self) {
        for (index, object) in self.fleet.iter().enumerate() {
            let object = object.borrow();
            let value = |name: &str| {
                object
                    .failures
                    .iter()
                    .find(|(key, _)| key.eq_ignore_ascii_case(name))
                    .map_or(0.0, |(_, value)| *value)
            };
            self.consist
                .set_brake_failure(index, value("BRAKE_FADE"), value("BRAKE_LOCK"));
        }
    }

    /// Copies each control marked `ApplyToConsist` on the driven vehicle to the other vehicles
    /// that have it, every frame (`cConsist` `SetFromJumperCable`): the value, clamped to the
    /// receiver's range. Targets are left alone, no `OnControlValueChange` is raised and nothing
    /// is negated, not even `Reverser` (spec: consist.md). The trailing cars of a multiple unit
    /// work their engines, and so their sounds, from these.
    fn apply_to_consist(&mut self) {
        let driven = self.vehicle.borrow();
        let controls = &driven.controls;
        for name in controls.names() {
            if !controls.setting(name).is_some_and(|s| s.apply_to_consist) {
                continue;
            }
            let value = controls.value(name).unwrap_or(0.0);
            for (index, object) in self.fleet.iter().enumerate() {
                if index == self.driver {
                    continue;
                }
                object.borrow_mut().controls.apply(name, value);
            }
        }
    }

    /// Gives every vehicle's scripts what the simulation knows now.
    fn tell_scripts(&self, slope: f32) {
        let mass: f32 = self
            .consist
            .cars
            .iter()
            .map(|car| car.mass + car.cargo)
            .sum();
        for (index, (object, flipped)) in self.fleet.iter().zip(&self.flipped).enumerate() {
            let mut object = object.borrow_mut();
            let state = &mut object.state;
            if let Some((profile, places)) = &self.line
                && let Some(&(front, rear)) = places.get(index)
            {
                state.track = Some(profile.clone());
                (state.front, state.rear) = (front, rear);
            }
            // Speed and effort take the sign of the way the vehicle faces; acceleration is the
            // consist's and is the same for every vehicle (spec: GetSpeed, GetAcceleration).
            let facing = if *flipped { -1.0 } else { 1.0 };
            state.speed = self.consist.speed() as f32 * facing;
            state.acceleration = self.consist.acceleration() as f32;
            state.tractive_effort = self.consist.effort() * facing;
            // Negative when the front points uphill (spec: GetGradient).
            state.gradient = -slope * 100.0;
            state.total_mass = mass;
            state.consist_mass = mass;
            state.consist_length = self.length;
        }
    }

    fn show_log(&mut self) {
        for line in self.host.take_log() {
            if self.logged < LOG_LIMIT {
                eprintln!("{line}");
                self.logged += 1;
                if self.logged == LOG_LIMIT {
                    eprintln!("script: more messages left out");
                }
            }
        }
    }

    /// The train hit the end of the track.
    pub fn halt(&mut self) {
        self.consist.halt();
    }

    pub fn status(&self) -> String {
        let levers = Controls::read(&self.controls());
        let reverser = match levers.reverser {
            r if r > 0.0 => "forwards",
            r if r < 0.0 => "backwards",
            _ => "neutral",
        };
        let lever = |name: Option<&str>| {
            name.and_then(|name| Some(format!("{name} {:+.2}", self.controls().value(name)?)))
                .unwrap_or_default()
        };
        // Forwards is the way the driver faces.
        let facing = if self.driver_turned() { -1.0 } else { 1.0 };
        format!(
            "{:.1} mph   {}   {}   reverser {reverser}   effort {:.2}   accel {:+.2} m/s²",
            self.consist.speed() * facing * 2.236_94,
            lever(self.power),
            lever(self.brake),
            self.consist.effort() * facing as f32,
            self.consist.acceleration() * facing,
        )
    }

    /// What the HUD shows of the train.
    pub fn reading(&self) -> Reading {
        let levers = Controls::read(&self.controls());
        let controls = self.controls();
        let lever = |name: Option<&str>| {
            let name = name?;
            Some(Lever {
                value: controls.value(name)?,
                min: controls.minimum(name)?,
                max: controls.maximum(name)?,
            })
        };
        Reading {
            speed: self.consist.speed(),
            acceleration: self.consist.acceleration(),
            power: lever(self.power),
            brake: lever(self.brake),
            reverser: levers.reverser,
            pipe_bar: self.consist.pipe_bar(self.driver),
            cylinder_bar: self.consist.cylinder_bar(self.driver),
            rpm: controls.value("RPM"),
            amps: controls.value("Ammeter"),
        }
    }

    /// Live values behind the driver's instruments, for the F5 debug panel.
    pub fn debug_lines(&self) -> Vec<String> {
        let controls = self.controls();
        let mut lines = vec![format!(
            "speed {:+.2} m/s  accel {:+.3} m/s2  effort {:+.3}  mass {:.1} t",
            self.consist.speed(),
            self.consist.acceleration(),
            self.consist.effort(),
            self.consist.mass()
        )];
        lines.push(format!(
            "scripted {}  Regulator driven by script {}",
            self.scripted,
            self.vehicle.borrow().driven_by_script.contains("Regulator")
        ));
        lines.push("controls (value -> target):".to_string());
        lines.extend(controls.names().take(18).map(|name| {
            format!(
                "{name}: {:+.3} -> {:+.3}",
                controls.value(name).unwrap_or_default(),
                controls.target(name).unwrap_or_default()
            )
        }));
        lines
    }
}

/// The names of a vehicle blueprint's children and theirs, in lower case, as a script may
/// address them. `None` if the blueprint cannot be read.
fn child_names(library: &Library, path: &Path) -> Option<HashSet<String>> {
    /// Objects that hold each other are not followed deeper than this.
    const DEPTH: usize = 8;

    fn add(library: &Library, bytes: &[u8], depth: usize, names: &mut HashSet<String>) -> bool {
        let Ok(object) = world::ObjectBlueprint::read(bytes) else {
            return false;
        };
        for child in object.children {
            names.insert(child.name.to_ascii_lowercase());
            let id = &child.blueprint;
            if let Some(Ok(bytes)) = library.read_blueprint(&id.provider, &id.product, &id.path)
                && depth > 0
            {
                add(library, &bytes, depth - 1, names);
            }
        }
        true
    }

    let mut names = HashSet::new();
    add(library, &std::fs::read(path).ok()?, DEPTH, &mut names).then_some(names)
}

/// The children of a vehicle's blueprint that have a model seen only from inside: each with
/// its blueprint file.
pub(crate) fn cab_children(
    library: &Library,
    blueprint: &[u8],
) -> Vec<(world::Child, Vec<u8>, world::ObjectBlueprint)> {
    let Ok(vehicle) = world::ObjectBlueprint::read(blueprint) else {
        return Vec::new();
    };
    let children = vehicle.children.into_iter();
    children
        .filter_map(|child| {
            let id = &child.blueprint;
            let bytes = library
                .read_blueprint(&id.provider, &id.product, &id.path)?
                .ok()?;
            let part = world::ObjectBlueprint::read(&bytes).ok()?;
            let seen = part.internal_view && !part.is_editor_only() && part.geometry.is_some();
            seen.then_some((child, bytes, part))
        })
        .collect()
}

/// Gives the vehicle's cab children their own nodes and animations, for scripts to move.
fn add_cab_parts(library: &Library, path: &Path, object: &mut VehicleObject) {
    let Ok(bytes) = std::fs::read(path) else {
        return;
    };
    for (child, _, blueprint) in cab_children(library, &bytes) {
        let part = object
            .parts
            .entry(child.name.to_ascii_lowercase())
            .or_default();
        for (id, path) in &blueprint.named_animations {
            match library.read_animation(path) {
                Some(Ok(animation)) => part.clips.add(id, Arc::new(animation)),
                Some(Err(error)) => eprintln!("animation {path}: {error}"),
                None => eprintln!("animation {path}: not found"),
            }
        }
    }
}

fn vehicle_number(
    library: &Library,
    list: &Option<String>,
    usage: &mut HashMap<String, Vec<u32>>,
    seed: &mut u32,
) -> Option<String> {
    let list = list.as_deref()?;
    let path = format!("{}.dcsv", list.replace('\\', "/"));
    let Some(bytes) = library.read(&path) else {
        eprintln!("numbering list not found: {path}");
        return None;
    };
    let bytes = match bytes {
        Ok(bytes) => bytes,
        Err(error) => {
            eprintln!("numbering list {path}: {error}");
            return None;
        }
    };
    let numbers = match world::read_numbering_list(&bytes) {
        Ok(numbers) => numbers,
        Err(error) => {
            eprintln!("numbering list {path}: {error}");
            return None;
        }
    };
    if numbers.is_empty() {
        return None;
    }

    let counts = usage
        .entry(list.replace('\\', "/").to_lowercase())
        .or_insert_with(|| vec![0; numbers.len()]);
    if counts.len() != numbers.len() {
        *counts = vec![0; numbers.len()];
    }
    let least_used = *counts.iter().min()?;
    let candidates: Vec<usize> = counts
        .iter()
        .enumerate()
        .filter_map(|(index, &count)| (count == least_used).then_some(index))
        .collect();

    // Match the game's rand() % candidate_count tie-break (MSVC CRT LCG).
    *seed = seed.wrapping_mul(214013).wrapping_add(2531011);
    let random = (*seed >> 16) & 0x7fff;
    let selected = candidates[random as usize % candidates.len()];
    counts[selected] = counts[selected].saturating_add(1);
    Some(numbers[selected].clone())
}

/// The mapper file for the driver's difficulty level, Expert unless the vehicle has no Expert
/// mapper (then the nearest level that has one). Found beside the vehicle in an `InputMapper(s)`
/// folder, directly or under `CommonResource`, or in the core folder.
fn find_mapper(library: &Library, blueprint: &Path, names: &[String; 3]) -> Option<InputMapper> {
    // The blueprint lists stop-and-go, intermediate, expert; try expert first.
    let name = names.iter().rev().find(|name| !name.is_empty())?;
    let mut folders = Vec::new();
    let mut folder = blueprint.parent();
    while let Some(dir) = folder {
        if let Ok(inside) = dir.strip_prefix(library.root()) {
            let inside = inside.to_string_lossy();
            for mapper_dir in ["InputMapper", "InputMappers"] {
                folders.push(format!("{inside}/{mapper_dir}"));
                folders.push(format!("{inside}/CommonResource/{mapper_dir}"));
            }
        }
        folder = dir.parent();
    }
    folders.push("Kuju/RailSimulatorCore/InputMappers".to_owned());
    let file = folders
        .iter()
        .find_map(|dir| library.find(&format!("{dir}/{name}.bin")))
        .or_else(|| find_mapper_in_pack(library, blueprint, name))?;
    let bytes = std::fs::read(&file).ok()?;
    InputMapper::read(&bytes)
        .map_err(|error| eprintln!("{}: {error}", file.display()))
        .ok()
}

/// A mapper named by the blueprint but kept elsewhere in the same pack, such as `Class365/AP/InputMappers`
/// for a livery in `Class365/NSE_AP`. ASSUMPTION: the game finds mappers by name across the pack
/// (IDA: `iInputMapper::FindInputMapper`); the vehicle's pack is searched first, then the others of its provider.
fn find_mapper_in_pack(library: &Library, blueprint: &Path, name: &str) -> Option<PathBuf> {
    fn search(dir: &Path, name: &str, depth: usize) -> Option<PathBuf> {
        let mut inside = Vec::new();
        for entry in std::fs::read_dir(dir).ok()?.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let folder = entry.file_name().to_string_lossy().to_lowercase();
            if matches!(folder.as_str(), "inputmapper" | "inputmappers") {
                let file = format!("{}.bin", name.to_lowercase());
                let found = std::fs::read_dir(&path)
                    .ok()?
                    .flatten()
                    .find(|f| f.file_name().to_string_lossy().to_lowercase() == file);
                if let Some(found) = found {
                    return Some(found.path());
                }
            } else if depth > 0 {
                inside.push(path);
            }
        }
        inside
            .into_iter()
            .find_map(|path| search(&path, name, depth - 1))
    }
    let inside = blueprint.strip_prefix(library.root()).ok()?;
    let mut parts = inside.components();
    let provider = library.root().join(parts.next()?);
    let pack = provider.join(parts.next()?);
    // A pack may name a mapper of another by the same provider (the Class 465 pack's Class 365s
    // use `365_AP` of the ECMLS pack).
    search(&pack, name, 6).or_else(|| {
        std::fs::read_dir(&provider)
            .ok()?
            .flatten()
            .filter(|other| other.path() != pack && other.path().is_dir())
            .find_map(|other| search(&other.path(), name, 6))
    })
}

/// A key as the mapper files write it.
fn button_name(key: KeyCode) -> Option<String> {
    let text = format!("{key:?}");
    if let Some(letter) = text.strip_prefix("Key") {
        return Some(format!("Key_{letter}"));
    }
    if let Some(digit) = text.strip_prefix("Digit") {
        return Some(format!("Key_{digit}"));
    }
    Some(
        match key {
            KeyCode::Period => "Key_Period",
            KeyCode::Comma => "Key_Comma",
            KeyCode::Quote => "Key_Apostophe",
            KeyCode::Semicolon => "Key_SemiColon",
            KeyCode::Slash => "Key_Slash",
            KeyCode::BracketLeft => "Key_Left_Bracket",
            KeyCode::BracketRight => "Key_Right_Bracket",
            KeyCode::Space => "Key_Space",
            KeyCode::Backspace => "Key_Backspace",
            KeyCode::NumpadEnter => "NumPad_Enter",
            KeyCode::F7 => "Key_F7",
            KeyCode::F8 => "Key_F8",
            _ => return None,
        }
        .to_owned(),
    )
}

/// The data of an air brake from its blueprint.
fn air_data(blueprint: &world::AirBrakeBlueprint) -> physics::AirBrakeData {
    use physics::{AirBrakeData, Auxiliary, Distributor, Emergency};
    AirBrakeData {
        equipment_type: blueprint.equipment_type,
        graduated_release: blueprint.graduated_release,
        max_release_rate: blueprint.max_release_rate,
        max_application_rate: blueprint.max_application_rate,
        max_cylinder_pressure: blueprint.max_cylinder_pressure,
        pressure_for_max_force: blueprint.pressure_for_max_force,
        max_system_pressure: blueprint.max_system_pressure,
        min_system_pressure: blueprint.min_system_pressure,
        triple_valve_ratio: blueprint.triple_valve_ratio,
        retainer_type: blueprint.retainer_type,
        retainer_slow_release_rate: blueprint.retainer_slow_release_rate,
        pressure_gain: blueprint.pressure_gained_from_one_pipe_pounds,
        auxiliary: blueprint
            .auxiliary
            .map(|(max_charging_rate, max_reservoir_pressure)| Auxiliary {
                max_charging_rate,
                max_reservoir_pressure,
            }),
        emergency: blueprint
            .emergency
            .map(|(reservoir_pressure, charge_rate)| Emergency {
                reservoir_pressure,
                charge_rate,
            }),
        distributor: blueprint.distributor.map(|d| Distributor {
            normal_full_release_pressure: d.normal_full_release_pressure,
            train_pipe_control_ratio: d.train_pipe_control_ratio,
            max_emergency_res_pressure: d.max_emergency_res_pressure,
            emergency_application_pressure: d.emergency_application_pressure,
        }),
    }
}

fn vacuum_data(blueprint: &world::AirBrakeBlueprint) -> physics::VacuumData {
    physics::VacuumData {
        max_release_rate: blueprint.max_release_rate,
        max_application_rate: blueprint.max_application_rate,
        max_cylinder_pressure: blueprint.max_cylinder_pressure,
        pressure_for_max_force: blueprint.pressure_for_max_force,
        max_system_pressure: blueprint.max_system_pressure,
        min_system_pressure: blueprint.min_system_pressure,
    }
}

/// One brake assembly from its air data, vacuum data or (a dual brake) both. With `valves`, one
/// with a brake control gets a driver's valve: the air one of a dual brake.
fn brake_gear(
    air: Option<&world::AirBrakeBlueprint>,
    vacuum: Option<&world::AirBrakeBlueprint>,
    air_system: Option<&world::AirSystemBlueprint>,
    valves: bool,
) -> Option<physics::BrakeGear> {
    use physics::{BrakeGear, ControlData, HandleValve};
    let first = air.or(vacuum)?;
    let per_tonne = first.max_force_percent / 100.0;
    let mut gear = match (air, vacuum) {
        (Some(air), vacuum) => {
            let mut gear = BrakeGear::new(air_data(air), per_tonne);
            if let Some(vacuum) = vacuum {
                gear.add_vacuum(vacuum_data(vacuum));
            }
            gear
        }
        (None, _) => BrakeGear::new_vacuum(vacuum_data(first), per_tonne),
    };
    gear.hand_brake_force = first
        .hand_brake_force
        .max(vacuum.map_or(0.0, |v| v.hand_brake_force));
    gear.proportional = first.proportional;
    if let Some(control) = first.control.as_ref().filter(|_| valves) {
        let handle = HandleValve::new(
            first.max_system_pressure,
            ControlData {
                max_quick_release_rate: control.max_quick_release_rate,
                emergency_application_rate: control.emergency_application_rate,
                minimum_reduction: control.minimum_reduction_pressure,
                full_service_drop: control.full_service_pressure_drop,
                max_drop_normal: control.max_pressure_drop_in_normal_application,
                min_continuous_release_rate: control.min_continuous_service_release_rate,
            },
        );
        let reservoir = air_system.map_or(first.max_system_pressure, |air| {
            air.main_res_max_air_pressure
        });
        let system = air_system.map(|air| physics::AirSystem {
            volume: air.reservoir_volume,
            restart_pressure: air.restart_pressure,
            cut_out_pressure: air.cut_out_pressure,
            compressor_rate: air.compressor_power_rating,
        });
        gear = gear.with_valve(handle, reservoir, system);
    }
    Some(gear)
}

/// Gives a car its train and loco brakes. `valves` is for a vehicle with an engine simulation:
/// only those have their brake valves worked.
fn fit_brakes(
    car: &mut Car,
    brakes: &world::BrakeBlueprints,
    air_system: Option<&world::AirSystemBlueprint>,
    valves: bool,
) {
    car.brake_gear = brake_gear(
        brakes.air.as_ref(),
        brakes.vacuum.as_ref(),
        air_system,
        valves,
    );
    let loco = brakes.loco.as_ref();
    let is_vacuum = loco.is_some_and(|l| matches!(l.equipment_type, 4 | 5 | 9));
    car.loco_gear = brake_gear(
        loco.filter(|_| !is_vacuum),
        loco.filter(|_| is_vacuum),
        None,
        valves,
    );
}

/// One vehicle's physics, with its blueprint for the controls.
/// The wheel nodes of a vehicle's bogies, with their radii.
fn wheels_of(library: &Library, blueprint: &VehicleBlueprint) -> Vec<(String, f32)> {
    let mut wheels = Vec::new();
    for bogie in &blueprint.bogies {
        let id = &bogie.blueprint;
        let Some(bytes) = library.read_blueprint(&id.provider, &id.product, &id.path) else {
            continue;
        };
        let bytes = bytes.map_err(|e| e.to_string());
        match bytes.and_then(|bytes| world::BogieBlueprint::read(&bytes).map_err(|e| e.to_string()))
        {
            Ok(bogie) => wheels.extend(
                bogie
                    .axles
                    .into_iter()
                    .filter(|a| !a.node.is_empty())
                    .map(|a| (a.node, a.radius)),
            ),
            Err(error) => eprintln!("{}: {error}", id.path),
        }
    }
    wheels.retain(|(_, radius)| *radius > 0.001);
    wheels
}

fn open_car(library: &Library, path: &Path) -> Result<(Car, VehicleBlueprint, Option<String>)> {
    let read =
        |path: &Path| std::fs::read(path).map_err(|error| format!("{}: {error}", path.display()));
    let vehicle = VehicleBlueprint::read(&read(path)?)
        .map_err(|error| format!("{}: {error}", path.display()))?;
    let mut car = Car {
        mass: vehicle.mass,
        cargo: 0.0,
        resistance: Resistance {
            drag: vehicle.drag,
            rolling: vehicle.rolling_friction,
        },
        brake: physics::DEFAULT_BRAKE,
        brake_gear: None,
        loco_gear: None,
        // A loco brake lever nobody drives sits at its default.
        loco_lever: vehicle
            .controls
            .iter()
            .find(|setting| setting.name == "EngineBrakeControl")
            .map(|setting| controls::read_brake_lever(setting, setting.limit(setting.default))),
        dynamic_brake: None,
        power_cut: None,
        anti_slip_pressure: 0.0,
        engine: None,
        reversed: false,
    };
    // Coaches and wagons hold their brakes in their own blueprint.
    fit_brakes(&mut car, &vehicle.brakes, None, false);
    if let Some(brake) = vehicle
        .brakes
        .air
        .as_ref()
        .or(vehicle.brakes.vacuum.as_ref())
    {
        car.brake = brake.max_force_percent / 100.0;
    }
    let mut sim_script = None;
    if let Some(id) = &vehicle.engine_simulation {
        let bytes = library
            .read_blueprint(&id.provider, &id.product, &id.path)
            .ok_or_else(|| format!("the engine simulation {} is not installed", id.path))?
            .map_err(|error| format!("{}: {error}", id.path))?;
        let simulation =
            EngineSimBlueprint::read(&bytes).map_err(|error| format!("{}: {error}", id.path))?;
        let curve = |name: &str| -> Result<Curve> {
            if name.is_empty() {
                return Ok(Curve::new(Vec::new()));
            }
            let file = library
                .find(&format!("{name}.dcsv"))
                .ok_or_else(|| format!("the curve {name} is not installed"))?;
            let points = read_curve(&read(&file)?)
                .map_err(|error| format!("{}: {error}", file.display()))?;
            Ok(Curve::new(points))
        };
        sim_script = simulation.script.clone();
        if let Some(percent) = simulation.brake_percent {
            car.brake = percent / 100.0;
        }
        // The engine simulation's brakes, or the vehicle's own where it has none.
        let brakes = if simulation.brakes == world::BrakeBlueprints::default() {
            &vehicle.brakes
        } else {
            &simulation.brakes
        };
        fit_brakes(&mut car, brakes, simulation.air_system.as_ref(), true);
        if let Some(dynamic) = &simulation.dynamic_brake {
            car.dynamic_brake = Some(physics::DynamicBrake::new(
                dynamic.delay,
                physics::KILONEWTONS_PER_POUND_FORCE * 1000.0 * dynamic.max_force,
                curve(&dynamic.effort_by_speed)?,
            ));
        }
        car.power_cut = Some(simulation.power_cut_pressure).filter(|&pressure| pressure > 0.0);
        car.anti_slip_pressure = simulation.anti_slip_pressure;
        match simulation.traction {
            Traction::Electric {
                max_force,
                max_speed,
                force_by_speed,
            } => {
                car.engine = Some(Engine::Electric(Electric {
                    max_force,
                    max_speed,
                    force_by_speed: curve(&force_by_speed)?,
                }));
            }
            Traction::Diesel {
                max_force,
                max_speed,
                power,
                has_thyristor_control,
                time_to_max_force,
                force_by_speed,
                force_by_throttle,
            } => {
                car.engine = Some(Engine::Diesel(Diesel {
                    max_force,
                    max_speed,
                    power,
                    thyristor: has_thyristor_control,
                    time_to_max_force,
                    force_by_speed: curve(&force_by_speed)?,
                    force_by_throttle: curve(&force_by_throttle)?,
                }));
            }
            Traction::Geared {
                max_force,
                max_continuous_force,
                max_speed,
                has_thyristor_control,
                time_to_max_force,
                force_by_throttle,
                gear_proportion,
                units,
            } => {
                let units = units
                    .into_iter()
                    .map(|unit| {
                        let gears = unit
                            .gears
                            .into_iter()
                            .map(|(top_speed, effort)| physics::Gear { top_speed, effort })
                            .collect();
                        physics::GearUnit::new(
                            unit.idle_rpm,
                            unit.max_rpm,
                            unit.rpm_change_per_second,
                            gears,
                        )
                    })
                    .collect();
                car.engine = Some(Engine::Geared(physics::Geared::new(
                    max_force,
                    max_continuous_force,
                    max_speed,
                    has_thyristor_control,
                    time_to_max_force,
                    curve(&force_by_throttle)?,
                    curve(&gear_proportion)?,
                    units,
                )));
            }
            Traction::Other(class) => {
                eprintln!("{class} is not done yet: this vehicle has no power");
            }
        }
    }
    Ok((car, vehicle, sim_script))
}

/// A script's path, which starts at the game's folder, as a path in `Assets`.
pub(crate) fn in_assets(path: &str) -> String {
    let path = path.replace('\\', "/");
    match path.split_once('/') {
        Some((root, rest)) if root.eq_ignore_ascii_case("Assets") => rest.to_string(),
        _ => path,
    }
}

#[cfg(test)]
mod tests {
    use world::VehicleBlueprint;

    #[test]
    fn the_aws_warning_brakes_after_3_7_seconds_unless_reset() {
        let mut aws = super::Aws::Warning(super::AWS_TIME);
        for _ in 0..36 {
            aws = aws.step(0.1, false);
        }
        assert!(matches!(aws, super::Aws::Warning(_)));
        aws = aws.step(0.2, false);
        assert_eq!(aws, super::Aws::Braking);
        // The brake stays on until the driver resets.
        assert_eq!(aws.step(1.0, false), super::Aws::Braking);
        assert_eq!(aws.step(0.016, true), super::Aws::Idle);
        let early = super::Aws::Warning(2.0);
        assert_eq!(early.step(0.016, true), super::Aws::Idle);
    }

    use super::*;
    use crate::fleet;

    fn assets() -> String {
        world::install_dir().join("Assets").display().to_string()
    }

    /// Drives the Class 166 for a few seconds: its own script has to turn `ThrottleAndBrake`
    /// into `Regulator`. `LOCO=file.bin` or `TRAIN=name` (a menu name) try other vehicles, with
    /// `SET=Control=1,...` to move levers first and `CONTROLS=1` to print them. Needs the game:
    /// The Class 156 sets `InCab` when told the camera came into its cab, and clears it when told
    /// it left; its sounds pick cab or outside samples by it.
    /// Cab sounds exist only with the camera in that cab, and the bogies count rail joints.
    #[test]
    #[ignore = "needs the game's files"]
    fn the_156_sounds_follow_the_camera() {
        let library = Arc::new(Library::new(assets()));
        let choices = fleet::list(&library, &["Steam"]);
        let choice = choices
            .iter()
            .find(|choice| choice.file.to_string_lossy().contains("Class156Pack01"))
            .expect("no Class 156 installed");
        let train = fleet::open(&library, &choice.file).unwrap();
        let vehicles: Vec<_> = train
            .vehicles
            .iter()
            .map(|vehicle| Vehicle {
                blueprint: vehicle.blueprint.clone(),
                flipped: vehicle.flipped,
                number: None,
            })
            .collect();
        let mut drive = Drive::open_consist(&library, &vehicles, train.driver, 1.0).unwrap();
        let places = drive.bogie_places().to_vec();
        println!("bogies at {places:?} of {} m", drive.length());
        let end = crate::consist_sound::TrackEnd {
            sound: Some(0),
            joint_distance: 18.0,
            ..Default::default()
        };
        let camera = render::Camera {
            position: glam::DVec3::new(9.0, 3.0, 0.0),
            yaw: 0.0,
            pitch: 0.0,
            fov: 1.0,
        };
        for frame in 0..1200 {
            drive.set_track(crate::audio::Under {
                ends: [end.clone(), end.clone()],
                curvatures: vec![0.0; places.len()],
            });
            drive.advance(1.0 / 60.0, 0.0);
            // As if it ran at 10 m/s: 200 m in all.
            drive.audio.as_mut().unwrap().feed(0.0, 10.0);
            let in_cab = frame >= 600;
            drive.listen(&camera, in_cab);
            // Forwards and full power, as the driver would: moving the levers, so that the
            // script hears of it.
            let mut levers = drive.controls_mut();
            if frame == 30 {
                levers.set_target("MasterKey", 1.0);
            }
            if frame == 60 {
                levers.set_target("VirtualReverser", 3.0);
                levers.set_target("VirtualBrake", 0.0);
                levers.set_target("DRA", 0.0);
            }
            // The AWS self-test sounds after the reverser leaves off, and brakes unless answered.
            if frame == 150 {
                levers.set_target("MyAWSReset", 1.0);
            }
            if frame == 165 {
                levers.set_target("MyAWSReset", 0.0);
            }
            if frame == 180 {
                levers.set_target("VirtualThrottle", 1.0);
            }
            drop(levers);
            if frame == 1199 {
                let rpm = |index: usize| drive.fleet[index].borrow().controls.value("AudioRPM");
                println!("AudioRPM front {:?}, rear {:?}", rpm(0), rpm(1));
                assert!(rpm(0).unwrap() > 1000.0, "front {:?}", rpm(0));
                assert!(rpm(1).unwrap() > 1000.0, "rear {:?}", rpm(1));
            }
            if frame == 599 || frame == 1199 {
                let (components, bogies) = drive.audio.as_ref().unwrap().running();
                let cab_sounds = components
                    .iter()
                    .filter(|(_, name)| name.contains("Cab"))
                    .count();
                assert_eq!(cab_sounds > 0, in_cab, "{components:?}");
                println!("in cab {in_cab}: {bogies:?}");
                // Joints 18 m apart: 100 m is about five of them over each of two axles.
                let joints = bogies[0].expect("the first bogie is heard");
                assert!(joints >= 8.0, "{bogies:?}");
            }
        }
    }

    #[test]
    #[ignore = "needs the game's files"]
    fn the_156_knows_when_the_camera_is_in_its_cab() {
        let library = Arc::new(Library::new(assets()));
        let choices = fleet::list(&library, &["Steam"]);
        let choice = choices
            .iter()
            .find(|choice| choice.file.to_string_lossy().contains("Class156Pack01"))
            .expect("no Class 156 installed");
        let train = fleet::open(&library, &choice.file).unwrap();
        let vehicles: Vec<_> = train
            .vehicles
            .iter()
            .map(|vehicle| Vehicle {
                blueprint: vehicle.blueprint.clone(),
                flipped: vehicle.flipped,
                number: None,
            })
            .collect();
        let mut drive = Drive::open_consist(&library, &vehicles, train.driver, 0.0).unwrap();
        let in_cab = |drive: &Drive| drive.controls().value("InCab");
        drive.advance(0.1, 0.0);
        assert_eq!(in_cab(&drive), Some(0.0));
        drive.tell_camera(true);
        drive.advance(0.1, 0.0);
        assert_eq!(in_cab(&drive), Some(1.0));
        drive.tell_camera(false);
        drive.advance(0.1, 0.0);
        assert_eq!(in_cab(&drive), Some(0.0));
    }

    /// Points from the driver's seat of the Class 166 at each of its levers and buttons, then
    /// works what is hit. `cargo test -p viewer cab_mouse -- --ignored --nocapture`.
    #[test]
    #[ignore = "needs the game's files"]
    fn cab_mouse_works_the_166() {
        use glam::{Mat4, Vec3};

        let library = Arc::new(Library::new(assets()));
        let loco = format!(
            "{}/Kuju/RailSimulator/RailVehicles/Diesel/Class166/Default/DMOS/class166_dmos.bin",
            assets()
        );
        let mut drive = Drive::open(&library, Path::new(&loco), 0.0).unwrap();
        let model =
            assets::read_model(&std::fs::read(drive.cab_model().unwrap()).unwrap()).unwrap();
        let mesh = render::PickMesh::new(&model);
        let to_model = |mut node: Option<usize>| {
            let mut matrix = Mat4::IDENTITY;
            while let Some(index) = node {
                matrix = Mat4::from_cols_array(&model.transforms[index].local) * matrix;
                node = model.transforms[index].parent;
            }
            matrix
        };
        let eye = Vec3::from(drive.cab().unwrap().offset);
        let blueprint = VehicleBlueprint::read(&std::fs::read(&loco).unwrap()).unwrap();
        let mut hit = std::collections::BTreeSet::new();
        for element in &blueprint.cab_elements {
            // Aim at the corners and middles of the node's triangles until one is in sight.
            let found = model.draws.iter().any(|draw| {
                let Some(node) = draw.transform else {
                    return false;
                };
                if model.transforms[node].name != element.node {
                    return false;
                }
                let vertices = &model.vertex_buffers[draw.vertex_buffer].vertices;
                let range = draw.first_index as usize..;
                model.indices[range][..draw.index_count as usize]
                    .chunks(3)
                    .any(|corners| {
                        let middle = corners
                            .iter()
                            .map(|&i| {
                                Vec3::from(vertices[(draw.base_vertex + i) as usize].position)
                            })
                            .sum::<Vec3>()
                            / 3.0;
                        let target = to_model(draw.transform).transform_point3(middle);
                        let direction = (target - eye).normalize();
                        mesh.pick(eye, direction, 50.0, to_model) == Some(element.node.as_str())
                    })
            });
            println!(
                "{:16} {:20} {:?} {:?} {}",
                element.node,
                element.control,
                element.movement,
                element.difficulty,
                if found { "in sight" } else { "NOT HIT" }
            );
            if found {
                hit.insert(element.node.clone());
            }
        }
        assert!(hit.contains("throttle_brake") && hit.contains("reverser") && hit.contains("horn"));

        drive.advance(0.05, 0.0);
        let value = |drive: &Drive, name: &str| drive.controls().value(name).unwrap();
        // Pull the combined lever back (towards power), a little at a time.
        let start = value(&drive, "ThrottleAndBrake");
        assert!(drive.cab_press(Some("throttle_brake"), [0.5, 0.5]));
        assert!(drive.cab_grabbed());
        for step in 1..=12 {
            drive.cab_drag([0.5, 0.5 - 0.0006 * step.min(11) as f32]);
            drive.advance(0.05, 0.0);
        }
        let dragged = value(&drive, "ThrottleAndBrake");
        drive.cab_release();
        for _ in 0..60 {
            drive.advance(0.05, 0.0);
        }
        let settled = value(&drive, "ThrottleAndBrake");
        println!("lever {start} -> {dragged} -> {settled}");
        assert!(dragged != start, "the drag did nothing");
        assert!(settled != start, "it went back");
        assert!(settled != dragged, "it did not settle in a notch");
        println!(
            "tooltip: {:?}",
            drive.cab_hover("throttle_brake").expect("no tooltip")
        );

        // Held buttons rise while held and spring back.
        assert!(drive.cab_press(Some("aws_reset"), [0.5, 0.5]));
        for _ in 0..30 {
            drive.advance(0.05, 0.0);
        }
        assert_eq!(value(&drive, "AWSReset"), 1.0);
        drive.cab_release();
        for _ in 0..30 {
            drive.advance(0.05, 0.0);
        }
        assert_eq!(value(&drive, "AWSReset"), 0.0);
    }

    /// `cargo test -p viewer scripts_drive -- --ignored --nocapture`.
    #[test]
    #[ignore = "needs the game's files"]
    fn scripts_drive_the_train() {
        let library = Arc::new(Library::new(assets()));
        let default = format!(
            "{}/Kuju/RailSimulator/RailVehicles/Diesel/Class166/Default/DMOS/class166_dmos.bin",
            assets()
        );
        let mut drive = if let Ok(wanted) = std::env::var("TRAIN") {
            let choices = fleet::list(&library, &["Steam"]);
            let choice = choices
                .iter()
                .find(|choice| choice.name.contains(&wanted))
                .expect("no such train");
            println!("{}", choice.name);
            let train = fleet::open(&library, &choice.file).unwrap();
            let vehicles: Vec<_> = train
                .vehicles
                .iter()
                .map(|vehicle| Vehicle {
                    blueprint: vehicle.blueprint.clone(),
                    flipped: vehicle.flipped,
                    number: None,
                })
                .collect();
            Drive::open_consist(&library, &vehicles, train.driver, 0.0).unwrap()
        } else {
            let loco = std::env::var("LOCO").unwrap_or(default);
            Drive::open(&library, Path::new(&loco), 0.0).unwrap()
        };
        assert!(drive.scripted, "the driven vehicle has no script");
        for name in std::env::var("SET").unwrap_or_default().split(',') {
            if let Some((name, value)) = name.split_once('=') {
                drive
                    .controls_mut()
                    .set_target(name, value.parse().unwrap());
            }
        }
        if std::env::var("NOKEY").is_err() {
            drive.key(KeyCode::KeyA, Modifiers::default());
        }
        for frame in 0..1800 {
            // KEYS=frame:Q,frame:-Q,...: a letter key goes down, or up with a `-`.
            for item in std::env::var("KEYS").unwrap_or_default().split(',') {
                if let Some((at, key)) = item.split_once(':')
                    && at.parse() == Ok(frame)
                {
                    let (up, letter) = key.strip_prefix('-').map_or((false, key), |k| (true, k));
                    let code = match letter {
                        "A" => KeyCode::KeyA,
                        "D" => KeyCode::KeyD,
                        "E" => KeyCode::KeyE,
                        "Q" => KeyCode::KeyQ,
                        "R" => KeyCode::KeyR,
                        _ => panic!("KEYS: unknown key {letter}"),
                    };
                    if up {
                        drive.key_up(code);
                    } else {
                        drive.key(code, Modifiers::default());
                    }
                }
            }
            drive.advance(1.0 / 30.0, 0.0);
            if std::env::var("LEVER").is_ok() && frame < 6 {
                let controls = drive.controls();
                println!(
                    "frame {frame}: value {:?} target {:?}",
                    controls.value("ThrottleAndBrake"),
                    controls.target("ThrottleAndBrake")
                );
            }
            if frame
                == std::env::var("HOLD")
                    .ok()
                    .and_then(|h| h.parse().ok())
                    .unwrap_or(60)
            {
                drive.key_up(KeyCode::KeyA);
            }
            if frame % 300 == 0
                || frame < 40 && frame % 5 == 0
                || std::env::var("DENSE").is_ok() && frame % 20 == 0 && frame < 400
            {
                println!("{frame:5} {}", drive.status());
                if std::env::var("CONTROLS").is_ok() {
                    let controls = drive.controls();
                    let list: Vec<_> = controls
                        .names()
                        .filter_map(|name| Some(format!("{name}={:.2}", controls.value(name)?)))
                        .collect();
                    println!("      {}", list.join(" "));
                }
            }
        }
        if std::env::var("CONTROLS").is_ok() {
            let mut driven: Vec<_> = drive
                .vehicle
                .borrow()
                .driven_by_script
                .iter()
                .cloned()
                .collect();
            driven.sort();
            println!("controls the script wrote: {}", driven.join(" "));
        }
        if std::env::var("TRAIN").is_err() {
            let regulator = drive.controls().value("Regulator").unwrap_or(0.0);
            assert!(regulator > 0.9, "the script left Regulator at {regulator}");
        }
    }

    /// The Class 375 opens its left doors when the control goes to 1, shows its lamps by the
    /// headlight switch and moves its cab needles; needs the game's files.
    #[test]
    #[ignore = "needs the game's files"]
    fn animations_follow_controls() {
        let library = Arc::new(Library::new(assets()));
        let blueprint = format!(
            "{}/DTG/Class375Pack01/RailVehicles/Electric/Class375/SE-Grey-8/Class375_DMOC.bin",
            assets()
        );
        let mut drive = Drive::open(&library, Path::new(&blueprint), 0.0).unwrap();
        drive.advance(1.0 / 30.0, 0.0);
        let first = drive.take_updates();
        let (_, start) = first.iter().find(|(vehicle, _)| *vehicle == 0).unwrap();
        println!(
            "at the start: {} poses, {} shown",
            start.poses.len(),
            start.shown.len()
        );
        for (name, _) in &start.shown {
            println!("  node {name}");
        }
        drive.controls_mut().set_value("DoorsOpenCloseLeft", 1.0);
        let mut moved = Vec::new();
        for _ in 0..90 {
            drive.advance(1.0 / 30.0, 0.0);
            for (_, update) in drive.take_updates() {
                moved.extend(
                    update
                        .poses
                        .into_iter()
                        .map(|pose| (pose.node, pose.translation)),
                );
            }
        }
        let door = moved
            .iter()
            .filter(|(node, _)| node.starts_with("door"))
            .count();
        println!(
            "{} poses after the doors opened, {door} on door nodes",
            moved.len()
        );
        assert!(door > 0, "no door node moved");
        let last = moved
            .iter()
            .rev()
            .find(|(node, _)| node.starts_with("door"))
            .unwrap();
        println!("last door pose: {last:?}");
    }

    /// The Class 375's bogies name wheel nodes, which turn with the distance run; needs the
    /// game's files.
    #[test]
    #[ignore = "needs the game's files"]
    fn wheels_follow_distance() {
        let library = Arc::new(Library::new(assets()));
        let blueprint = format!(
            "{}/DTG/Class375Pack01/RailVehicles/Electric/Class375/SE-Grey-8/Class375_DMOC.bin",
            assets()
        );
        let bytes = std::fs::read(&blueprint).unwrap();
        let vehicle = VehicleBlueprint::read(&bytes).unwrap();
        let wheels = wheels_of(&library, &vehicle);
        println!("{wheels:?}");
        assert!(wheels.len() >= 4, "{wheels:?}");
        let (node, radius) = wheels[0].clone();
        let mut object = VehicleObject::new(ControlSet::new(vehicle.controls.clone()));
        let mut animator = Animator::new(&library, &vehicle.animations, wheels, &mut object);
        let update = animator.step(
            0.1,
            std::f32::consts::PI as f64 * f64::from(radius),
            LEVEL,
            &mut object,
        );
        let spin = update.spins.iter().find(|(n, _)| *n == node).unwrap().1;
        assert!((spin - std::f32::consts::PI).abs() < 1e-3, "{spin}");
    }
}

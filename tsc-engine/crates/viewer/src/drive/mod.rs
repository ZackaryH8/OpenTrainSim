//! A player's hands on a train: the levers, and the physics that answers them.
//!
//! This file holds the `Drive` type and what ties the parts together. The children: `vehicle` builds
//! the cars from blueprints, `input` turns keys and the mouse into control changes, `brakes` runs the
//! brake system and AWS, `doors` the passenger doors, and `report` what the driver reads.

use std::cell::{Ref, RefCell, RefMut};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use assets::Library;
use controls::ControlSet;
use glam::{Mat3, Vec3};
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

mod brakes;
mod doors;
mod input;
mod report;
mod vehicle;
use brakes::*;
use vehicle::*;
pub(crate) use vehicle::{cab_children, in_assets};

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
    /// The scenario is a career one (`eCareerScenarioClass`).
    pub(crate) career: bool,
    /// The player's `GameplayExitOnSPAD` option.
    pub(crate) exit_on_spad: bool,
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
    /// What the scripts of a vehicle have done to its lights, by the name they used.
    pub fn lights(&self, car: usize) -> Option<std::cell::Ref<'_, HashMap<String, script::Light>>> {
        let object = self.fleet.get(car)?.borrow();
        Some(std::cell::Ref::map(object, |object| &object.lights))
    }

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
            "driving {} vehicles of {:.0} t, {} pulling",
            cars.len(),
            cars.iter().map(|car| car.mass).sum::<f32>(),
            cars.iter()
                .filter(|car| car.engine.is_some() && car.powered)
                .count(),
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
            cab.as_ref().map(|cab| cab.viewpoints[0].offset),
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
            career: false,
            exit_on_spad: false,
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
    pub fn cab(&self) -> Option<&CabCamera> {
        self.cab.as_ref()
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
            // The game acts on 11 and 12 only when its control type is 2, which is Expert
            // (`cEngineSimCabControls::selectController`); the player drives at `LEVEL`.
            11 if LEVEL == controls::Difficulty::Expert => {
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
            12 if LEVEL == controls::Difficulty::Expert
                && matches!(argument, "blocked" | "overspeed2") =>
            {
                self.controls_mut().set_value("EmergencyBrake", 1.0);
            }
            // A signal passed at danger (`cEngine::vf14`): the drive ends if the player's option
            // `GameplayExitOnSPAD` is on (it is off by default) or in a career scenario.
            14 if self.career || self.exit_on_spad => {
                self.scenario.borrow_mut().signal_passed_at_danger();
            }
            // Otherwise it is scored as an operational error of type 2, worth 1.
            14 => self.scenario.borrow_mut().record_operational_error(2, 1.0),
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

    /// The train hit the end of the track.
    pub fn halt(&mut self) {
        self.consist.halt();
    }
}

#[cfg(test)]
mod tests;

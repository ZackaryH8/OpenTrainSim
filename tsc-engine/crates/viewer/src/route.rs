//! Shows a route, loading what is near the camera.

use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::rc::Rc;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use assets::{Library, Texture};
use glam::{DVec3, Mat3, Mat4, Quat, Vec3};
use render::{
    Batch, Camera, GpuModel, Ground, GroundPictures, GroundPoint, GroundTile, GroundTileData,
    GroundTileLayer, NodePose, PickMesh, Placement, Renderer, Scene,
};
use script::TrackProfile;
use world::{
    BlueprintId, BogieBlueprint, CabCamera, Consist, Curve, Direction, End, Entity, Error,
    GroundCells, GroundMix, GroundStyle, Guid, HeadOutCamera, HeightGrid, HeightPoint,
    JunctionSave, Layer, Property, PropertyKind, Ribbon, Route, SpawnPoint, Switch, TILE_SIZE,
    Terrain, TimberRules, TrackFollower, TrackGraph, TrackLine, TrackRules, VehicleBlueprint,
};

use crate::animate;
use crate::args::Args;
use crate::audio::Under;
use crate::camera::{self, Rig};
use crate::coupler::{self, Couplers};
use crate::dash;
use crate::drive::{Drive, Places, Vehicle};
use crate::fleet;
use crate::hud;
use crate::loader::{Result, Text, open_model};
use crate::place;
use crate::points::{Blade, Points};
use crate::popup::{Next, Popups, Words};
use crate::scenery::{Crowd, Loader, Object, SceneSound, without_copies};
use crate::signals::{self, Signals};
use crate::surroundings::Surroundings;
use crate::timetable::{Observation, Outcome, Timetable};
use crate::track::{self, Junctions, Piece};
use crate::track_ahead::Line;
use crate::track_sound::TrackSounds;
use crate::ui::Ui;
use crate::work::Workers;
use render::Overlay;
use script::MessageKind;

type Tile = [i32; 2];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Job {
    Ground(Tile),
    Scenery(Tile),
}

enum Done {
    Ground(Option<GroundTileData>),
    Scenery(Vec<Object>, Vec<Blade>, Vec<SceneSound>),
}

/// The scenario started: what a train of it needs.
struct Started {
    /// For its script.
    folder: std::path::PathBuf,
    /// How it sets the points.
    junctions: Vec<JunctionSave>,
    /// The train it has placed for the player.
    player: Option<Consist>,
    /// What it adds to the track.
    added: Vec<(Guid, Property)>,
    words: Words,
}

/// The stretches of each named marker: ribbon, from and to.
type Markers = HashMap<String, Vec<(Guid, f32, f32)>>;

/// What the player is doing in the scenario's own train.
struct Task {
    timetable: Timetable,
    markers: Markers,
}

/// How far ahead the next stop is looked for, metres.
const STOP_REACH: f32 = 30_000.0;

/// Where a new train goes.
#[derive(Clone, Copy)]
enum Stand<'a> {
    Spawn(&'a SpawnPoint),
    /// Where the scenario has the player's train.
    Placed(&'a Consist),
}

pub struct RouteView {
    ground: Ground,
    ground_tiles: HashMap<Tile, Option<GroundTile>>,
    scenery_tiles: HashMap<Tile, Vec<Object>>,
    /// The switch blades of the tiles in `scenery_tiles`.
    blades: HashMap<Tile, Vec<Blade>>,
    /// All of `scenery_tiles`.
    crowd: Crowd,
    /// Seconds the route has run.
    clock: f64,
    workers: Workers<Job, Done>,
    source: Arc<Source>,
    /// How far to see, in metres.
    distance: f64,
    /// Where the camera was when the wanted tiles were last chosen.
    chosen_at: Option<Tile>,
    train: Option<Train>,
    /// The vehicle the camera is inside, and whether in its cab.
    inside: Option<(usize, bool)>,
    /// The time of day when `clock` read 0, seconds since midnight.
    midnight_offset: f64,
    scenario: Option<Started>,
    task: Option<Task>,
    popups: Popups,
    /// The route shows kilometres.
    metric: bool,
    surroundings: Surroundings,
    library: Arc<Library>,
}

/// Gives the renderer the picture that shiny surfaces reflect, from the game's folder.
pub fn load_reflection(renderer: &mut Renderer, game: &Path) {
    let path = game.join("dev/cubemap.dds");
    let map = std::fs::read(&path)
        .map_err(Box::<dyn std::error::Error>::from)
        .and_then(|bytes| Ok(assets::read_cube_map(&bytes)?));
    match map {
        Ok(map) => renderer.set_reflection(&map),
        Err(error) => eprintln!("{}: {error}", path.display()),
    }
}

/// Moves the front of a train. Going back, it takes the way it came at points, even ones
/// set against it, as the cars behind do.
fn move_front(front: &mut TrackFollower, graph: &TrackGraph, trail: &[Guid], distance: f32) -> f32 {
    let back = distance < 0.0;
    front.advance_preferring(graph, distance, |id| !back || trail.contains(&id))
}

/// The shape of each ribbon that has curves.
type Shapes = HashMap<Guid, (Vec<Curve>, Vec<HeightPoint>)>;

/// One vehicle of a train.
/// Where `stand` put a car, and what that says about its bogies.
struct Stood {
    place: Placement,
    /// How far each bogie is turned.
    yaws: Vec<f32>,
    frames: Vec<Option<place::Frame>>,
    slopes: Vec<f32>,
}

struct TrainCar {
    /// Index into `Train::models`; `None` if the pack has no model for it.
    model: Option<usize>,
    /// Faces the back of the train.
    flipped: bool,
    /// Metres from the front of the train to the middle of this vehicle.
    behind: f32,
    /// Metres.
    length: f32,
    /// Metres from the front of the train to the model's origin.
    origin: f32,
    /// Where its nodes are once animations have moved them. `None` until they do.
    pose: Option<NodePose>,
    /// Its couplers.
    ends: coupler::Ends,
    /// Per-car procedural text surfaces attached to the vehicle blueprint.
    text_models: Vec<TextModel>,
    /// The primary named texture set on the vehicle itself.
    root_digits: HashMap<String, String>,
    /// Last root text uploaded, so the base model is rebuilt only when scripts change it.
    root_text: Option<String>,
    /// Path needed to rebuild the vehicle's own procedural text.
    model_path: Option<std::path::PathBuf>,
    gear: RunningGear,
    /// Each bogie's last pose, kept for a bogie that has fewer than two axles.
    frames: Vec<Option<place::Frame>>,
    /// The slope under each bogie, rise per metre in the direction the train runs.
    slopes: Vec<f32>,
    /// Where it stands, from the last time the train was put on the track.
    place: Option<Placement>,
    views: Views,
}

/// What a vehicle's blueprint says about looking from it, besides the cab.
#[derive(Default)]
struct Views {
    passenger: Option<CabCamera>,
    /// The inside of the vehicle, drawn for the passenger view.
    interior: Option<std::path::PathBuf>,
    head_out: Option<HeadOutCamera>,
}

/// The passenger and head out views of the vehicle whose blueprint is at `path`.
fn read_views(library: &Library, path: &Path) -> Views {
    let Some(blueprint) = std::fs::read(path)
        .ok()
        .and_then(|bytes| VehicleBlueprint::read(&bytes).ok())
    else {
        return Views::default();
    };
    let file = |id: &Option<BlueprintId>| {
        let id = id.as_ref()?;
        library
            .read_blueprint(&id.provider, &id.product, &id.path)?
            .inspect_err(|error| eprintln!("{}: {error}", id.path))
            .ok()
    };
    let interior = library
        .find_model(&blueprint.passenger_interior)
        .map(|(path, _)| path);
    Views {
        // Without the inside of the vehicle there is nothing to sit in.
        passenger: file(&blueprint.passenger_camera)
            .filter(|_| interior.is_some())
            .and_then(|bytes| CabCamera::read(&bytes).ok())
            .map(|camera| camera.shifted(blueprint.collision_centre_x)),
        interior,
        head_out: file(&blueprint.head_out_camera)
            .and_then(|bytes| HeadOutCamera::read(&bytes).ok()),
    }
}

struct CabPart {
    /// The name scripts address it by.
    name: String,
    matrix: Mat4,
    path: std::path::PathBuf,
    primary: HashMap<String, String>,
    secondary: HashMap<String, String>,
    /// The primary and secondary text the model shows.
    texts: [Option<String>; 2],
    model: GpuModel,
    pose: NodePose,
}

struct TextModel {
    name: String,
    matrix: Mat4,
    path: std::path::PathBuf,
    digits: HashMap<String, String>,
    text: Option<String>,
    model: Option<usize>,
}

/// What a vehicle's blueprints say about how it stands on the track.
#[derive(Default)]
struct RunningGear {
    /// Front first. Empty if the vehicle has none that can be placed.
    bogies: Vec<place::Bogie>,
    /// The collision box: metres up to its middle, across and along.
    collision: [f32; 3],
    /// The front and back end of the vehicle: metres along it and up from its origin.
    ends: [[f32; 2]; 2],
}

impl RunningGear {
    fn read(library: &Library, blueprint: &Path) -> Self {
        let Some(vehicle) = fs::read(blueprint)
            .ok()
            .and_then(|bytes| VehicleBlueprint::read(&bytes).ok())
        else {
            return Self::default();
        };
        let mut bogies: Vec<_> = vehicle
            .bogies
            .iter()
            .filter_map(|bogie| {
                let id = &bogie.blueprint;
                let bytes = library
                    .read_blueprint(&id.provider, &id.product, &id.path)?
                    .ok()?;
                let read = BogieBlueprint::read(&bytes)
                    .inspect_err(|error| eprintln!("{}: {error}", id.path))
                    .ok()?;
                let mut axles: Vec<_> = read.axles.iter().map(|axle| axle.offset).collect();
                axles.sort_by(|a, b| b.total_cmp(a));
                (!axles.is_empty()).then_some(place::Bogie {
                    pivot: bogie.forward,
                    pivot_offset: read.pivot_offset,
                    axles,
                    geometry: read.geometry,
                })
            })
            .collect();
        bogies.sort_by(|a, b| b.pivot.total_cmp(&a.pivot));
        Self {
            bogies,
            collision: [
                vehicle.collision_centre,
                vehicle.collision_width,
                vehicle.collision_length,
            ],
            ends: [
                [vehicle.front_pivot, vehicle.front_pivot_y],
                [vehicle.back_pivot, vehicle.back_pivot_y],
            ],
        }
    }
}

/// Models running along the track, one behind the other.
struct Train {
    models: Vec<GpuModel>,
    /// The coupler models of the cars.
    couplers: Couplers,
    cars: Vec<TrainCar>,
    /// The player's car.
    driver: usize,
    graph: TrackGraph,
    shapes: Shapes,
    /// What holds along each ribbon, or stands beside it.
    properties: Properties,
    /// The front of the train.
    follower: TrackFollower,
    /// The ribbons the front has been over lately, so cars behind it take the same branches.
    trail: Vec<Guid>,
    /// Metres per second, in the direction the follower faces. Used without `drive`.
    speed: f64,
    /// The speed limits where the track has none laid on it.
    rules: Rules,
    /// The route shows kilometres.
    metric: bool,
    /// The driver's `ServiceClass` is freight (4 to 7): the secondary speed limits apply.
    secondary: bool,
    /// The line read for the scripts, and the metres moved since.
    line: Option<(Rc<TrackProfile>, f32)>,
    /// Which track sounds are where, for the driven train.
    track_sounds: TrackSounds,
    /// Physics and levers, when the train is driven.
    drive: Option<Drive>,
    /// The driven car's cab seen from inside, and its surfaces for the mouse to hit.
    cab: Option<(GpuModel, PickMesh)>,
    cab_pose: Option<NodePose>,
    /// The driven vehicle's other models that are only seen from inside, such as the AP
    /// Class 365's `CabChild` with its clock and lamps.
    cab_parts: Vec<CabPart>,
    /// The passenger interiors looked from so far, by their file.
    interiors: HashMap<std::path::PathBuf, Option<GpuModel>>,
    /// The route's signals, started once the train stands on it.
    signals: Option<Signals>,
}

type Properties = HashMap<Guid, Vec<Property>>;
type Rules = HashMap<BlueprintId, TrackRules>;
/// Of a junction: whether it is worked by hand, and its own time to move over.
type Motor = (bool, f32);

/// Metres the train moves before the line is read again for its scripts.
const LINE_STALE: f32 = 10.0;

/// The track rules the ribbons name. A blueprint that cannot be read is left out.
fn read_rules(properties: &Properties, library: &Library) -> Rules {
    let mut rules = Rules::new();
    for property in properties.values().flatten() {
        let PropertyKind::TrackRule(Some(id)) = &property.kind else {
            continue;
        };
        if rules.contains_key(id) {
            continue;
        }
        let Some(Ok(bytes)) = library.read_blueprint(&id.provider, &id.product, &id.path) else {
            continue;
        };
        match TrackRules::read(&bytes) {
            Ok(read) => {
                rules.insert(id.clone(), read);
            }
            Err(error) => eprintln!("{}: {error}", id.path),
        }
    }
    rules
}

/// The signals as the track network has them, and each junction's own time to move.
type SignalSetups = (signalling::Setups, Vec<f32>);

/// The track as the train needs it.
fn read_track(
    route: &Route,
    library: &Arc<Library>,
    saves: &[JunctionSave],
) -> Result<(
    TrackGraph,
    Shapes,
    Properties,
    Rules,
    TrackSounds,
    SignalSetups,
)> {
    let network = route.track()?;
    let mut graph = TrackGraph::new(&network);
    let sounds = TrackSounds::new(library, &network);
    let mut curves = HashMap::new();
    for tile in route.tiles(Layer::Track)? {
        curves.extend(route.track_curves(tile)?);
    }
    graph.apply_saves(&network, &curves, saves);
    let mut signals = signalling::read_setups(&network, library, |_, _| None);
    let motors = network
        .junctions
        .iter()
        .map(|j| j.transition_time)
        .collect();
    let shapes = network
        .ribbons
        .iter()
        .filter_map(|ribbon| {
            let curves = curves.remove(&ribbon.id)?;
            Some((ribbon.id, (curves, ribbon.heights.clone())))
        })
        .collect();
    let properties: Properties = network
        .ribbons
        .into_iter()
        .map(|ribbon| (ribbon.id, ribbon.properties))
        .collect();
    let rules = read_rules(&properties, library);
    let metric = route_metric(route);
    let links = signals.signals.iter_mut().flat_map(|s| &mut s.links);
    for link in links {
        let limit = link
            .place
            .and_then(|place| limit_at(&properties, &rules, &place, false));
        link.track_raw = limit;
        link.track_speed =
            limit.map(|limit| limit as f32 * if metric { 1.0 / 3.6 } else { 0.447_04 });
    }
    Ok((graph, shapes, properties, rules, sounds, (signals, motors)))
}

impl Train {
    /// Applies script text to the train's own number materials and named text children.
    fn update_text_models(&mut self, renderer: &mut Renderer) {
        let Some(drive) = &self.drive else { return };
        for (vehicle, car) in self.cars.iter_mut().enumerate() {
            let texts = drive.texts(vehicle);
            if let (Some(path), Some(digits), Some(text)) = (
                car.model_path.as_deref(),
                (!car.root_digits.is_empty()).then_some(&car.root_digits),
                texts.get(&(String::new(), 0)),
            ) && car.root_text.as_ref() != Some(text)
            {
                match crate::loader::open_text_model(
                    path,
                    &[Text {
                        text,
                        secondary: false,
                        digits,
                    }],
                    renderer,
                ) {
                    Ok(model) => {
                        let index = self.models.len();
                        self.models.push(model);
                        car.model = Some(index);
                        car.pose = self.models.last().map(GpuModel::rest_pose);
                        car.root_text = Some(text.clone());
                    }
                    Err(error) => eprintln!("vehicle text {}: {error}", vehicle),
                }
            }
            for text_model in &mut car.text_models {
                let text = texts
                    .get(&(text_model.name.clone(), 0))
                    .or_else(|| {
                        texts.iter().find_map(|((name, set), text)| {
                            (*set == 0 && name.eq_ignore_ascii_case(&text_model.name))
                                .then_some(text)
                        })
                    })
                    .or_else(|| {
                        (text_model.name.eq_ignore_ascii_case("ExtNumbers"))
                            .then(|| texts.get(&("ExtNumbers-new".to_owned(), 0)))
                            .flatten()
                    });
                let Some(text) = text else {
                    continue;
                };
                if text_model.text.as_ref() == Some(text) {
                    continue;
                }
                match crate::loader::open_text_model(
                    &text_model.path,
                    &[Text {
                        text,
                        secondary: false,
                        digits: &text_model.digits,
                    }],
                    renderer,
                ) {
                    Ok(model) => {
                        let index = self.models.len();
                        self.models.push(model);
                        text_model.model = Some(index);
                        text_model.text = Some(text.clone());
                    }
                    Err(error) => {
                        eprintln!("{} text on vehicle {vehicle}: {error}", text_model.name)
                    }
                }
            }
        }
        let texts = drive.texts(self.driver);
        for part in &mut self.cab_parts {
            let wanted = [0, 1].map(|set| {
                texts.iter().find_map(|((name, at), text)| {
                    (*at == set && name.eq_ignore_ascii_case(&part.name)).then(|| text.clone())
                })
            });
            if part.texts == wanted {
                continue;
            }
            let sets = [(&wanted[0], &part.primary), (&wanted[1], &part.secondary)];
            let written: Vec<_> = sets
                .iter()
                .enumerate()
                .filter_map(|(set, (text, digits))| {
                    Some(Text {
                        text: text.as_deref()?,
                        secondary: set == 1,
                        digits,
                    })
                })
                .collect();
            // The nodes are the same whatever the text, so the pose still fits.
            match crate::loader::open_text_model(&part.path, &written, renderer) {
                Ok(model) => part.model = model,
                Err(error) => eprintln!("{} text: {error}", part.name),
            }
            part.texts = wanted;
        }
        self.place_cars();
    }

    /// One model on the route's first stretch of track (`--train`).
    fn new(
        args: &Args,
        path: &Path,
        route: &Route,
        library: &Arc<Library>,
        renderer: &mut Renderer,
    ) -> Result<Self> {
        let (model, _) = open_model(path, &args.hidden, renderer)?;
        let (graph, shapes, properties, rules, track_sounds, signals) =
            read_track(route, library, &[])?;
        let (ribbon, _) = start_ribbon(route)?;
        let drive = args
            .loco
            .as_deref()
            .map(|loco| Drive::open(library, loco, args.throttle))
            .transpose()?;
        let (root_digits, text_models) = args
            .loco
            .as_deref()
            .and_then(|loco| std::fs::read(loco).ok())
            .map(|bytes| text_geometry(library, &bytes))
            .unwrap_or_default();
        let mut train = Self {
            models: vec![model],
            couplers: Couplers::default(),
            cars: vec![TrainCar {
                model: Some(0),
                flipped: false,
                behind: 0.0,
                length: 20.0,
                origin: 0.0,
                pose: None,
                ends: [None, None],
                text_models,
                root_digits,
                root_text: None,
                model_path: Some(path.to_owned()),
                gear: RunningGear::default(),
                frames: Vec::new(),
                slopes: Vec::new(),
                place: None,
                views: args
                    .loco
                    .as_deref()
                    .map(|loco| read_views(library, loco))
                    .unwrap_or_default(),
            }],
            driver: 0,
            graph,
            shapes,
            properties,
            rules,
            metric: route_metric(route),
            secondary: false,
            line: None,
            track_sounds,
            trail: vec![ribbon],
            follower: TrackFollower {
                ribbon,
                at: 0.0,
                forward: true,
            },
            speed: args.speed,
            cab: load_cab(drive.as_ref(), renderer),
            cab_pose: None,
            cab_parts: args
                .loco
                .as_deref()
                .and_then(|loco| std::fs::read(loco).ok())
                .map(|bytes| load_cab_parts(library, &bytes, renderer))
                .unwrap_or_default(),
            drive,
            interiors: HashMap::new(),
            signals: None,
        };
        train.place_cars();
        train.start_signals(signals, library);
        Ok(train)
    }

    /// A train standing on the route, ready to drive.
    fn standing(
        route: &Route,
        library: &Arc<Library>,
        renderer: &mut Renderer,
        train: &fleet::Train,
        stand: Stand<'_>,
        saves: &[JunctionSave],
        throttle: f32,
    ) -> Result<Self> {
        let (graph, shapes, properties, rules, track_sounds, signals) =
            read_track(route, library, saves)?;
        let mut models: Vec<GpuModel> = Vec::new();
        let mut loaded: HashMap<&Path, usize> = HashMap::new();
        let mut cars = Vec::new();
        let mut couplers = Couplers::default();
        let mut behind = 0.0;
        for vehicle in &train.vehicles {
            let blueprint_bytes = std::fs::read(&vehicle.blueprint).ok();
            let (root_digits, text_models) = blueprint_bytes
                .as_deref()
                .map(|bytes| text_geometry(library, bytes))
                .unwrap_or_default();
            let model = match vehicle.model.as_deref() {
                Some(path) => match loaded.get(path) {
                    Some(&index) => Some(index),
                    None => match open_model(path, &[], renderer) {
                        Ok((model, _)) => {
                            models.push(model);
                            loaded.insert(path, models.len() - 1);
                            Some(models.len() - 1)
                        }
                        Err(error) => {
                            eprintln!("{error}");
                            None
                        }
                    },
                },
                None => None,
            };
            cars.push(TrainCar {
                model,
                flipped: vehicle.flipped,
                behind: behind + vehicle.length / 2.0,
                length: vehicle.length,
                origin: behind
                    + vehicle.length / 2.0
                    + if vehicle.flipped {
                        -vehicle.origin
                    } else {
                        vehicle.origin
                    },
                pose: None,
                ends: couplers.ends(library, &vehicle.blueprint, renderer),
                text_models,
                root_digits,
                root_text: None,
                model_path: vehicle.model.clone(),
                gear: RunningGear::read(library, &vehicle.blueprint),
                frames: Vec::new(),
                slopes: Vec::new(),
                place: None,
                views: read_views(library, &vehicle.blueprint),
            });
            behind += vehicle.length;
        }
        // The front of the train, and the ribbons it stands on, back to front.
        let (follower, trail) = match stand {
            Stand::Spawn(spawn) => {
                let mut follower = TrackFollower {
                    ribbon: spawn.ribbon,
                    at: spawn.at,
                    forward: spawn.direction != Direction::Backwards,
                };
                // The offset names the end of the train that stands on the spawn point.
                if spawn.offset.contains("Rear") {
                    follower.advance(&graph, behind);
                }
                (follower, vec![follower.ribbon])
            }
            Stand::Placed(consist) => {
                let front = consist.front.ok_or("the train is not on the track")?;
                let follower = TrackFollower {
                    ribbon: front.ribbon,
                    at: front.at,
                    forward: front.direction != Direction::Backwards,
                };
                let rear = consist.rear.map_or(front.ribbon, |rear| rear.ribbon);
                // Some room past the train's length, as the rear may be just over a node.
                let trail = graph.way_behind(follower, rear, behind + 100.0);
                (follower, trail)
            }
        };
        let vehicles: Vec<_> = train
            .vehicles
            .iter()
            .map(|vehicle| Vehicle {
                blueprint: vehicle.blueprint.clone(),
                flipped: vehicle.flipped,
                number: vehicle.number.clone(),
            })
            .collect();
        let drive = Drive::open_consist(library, &vehicles, train.driver, throttle)?;
        let mut train = Self {
            models,
            couplers,
            cars,
            driver: train.driver,
            graph,
            shapes,
            properties,
            rules,
            metric: route_metric(route),
            secondary: false,
            line: None,
            track_sounds,
            trail,
            follower,
            speed: 0.0,
            cab: load_cab(Some(&drive), renderer),
            cab_pose: None,
            cab_parts: train
                .vehicles
                .get(train.driver)
                .and_then(|vehicle| std::fs::read(&vehicle.blueprint).ok())
                .map(|bytes| load_cab_parts(library, &bytes, renderer))
                .unwrap_or_default(),
            drive: Some(drive),
            interiors: HashMap::new(),
            signals: None,
        };
        train.place_cars();
        train.start_signals(signals, library);
        Ok(train)
    }

    /// Metres and metres per second, as the signals are told of the train.
    fn size_and_speed(&self) -> (f32, f32) {
        match &self.drive {
            Some(drive) => (drive.length(), drive.gauges().speed as f32),
            None => (
                self.cars.iter().map(|car| car.length).sum(),
                self.speed as f32,
            ),
        }
    }

    fn start_signals(&mut self, (setups, motors): SignalSetups, library: &Arc<Library>) {
        let (length, speed) = self.size_and_speed();
        let train = signals::train_at(self.follower, length, &self.trail, speed);
        if let Some(drive) = &mut self.drive {
            let sounds = setups.sounds.iter().map(|sound| (sound, None));
            drive.place_sounds(library, None, sounds);
        }
        self.signals = Some(Signals::start(
            setups,
            self.graph.clone(),
            motors,
            library,
            self.drive.as_ref().map(|drive| drive.scenario() as _),
            &train,
        ));
    }

    fn run_signals(&mut self, seconds: f64) {
        let (length, speed) = self.size_and_speed();
        let stretch = self
            .line
            .as_ref()
            .map(|&(_, since)| (since - length, since));
        if let Some(signals) = &mut self.signals {
            let train = signals::train_at(self.follower, length, &self.trail, speed);
            signals.frame(seconds, &train, self.drive.as_mut(), stretch);
            if let Some(drive) = &mut self.drive {
                signals.sound_parameters(|object, child, name, value| {
                    drive.set_parameter(object, child, name, value);
                });
            }
        }
    }

    /// Asks to pass the signal ahead at danger. Returns what to tell the player.
    fn request_pass(&mut self) -> Option<String> {
        let mut lead = self.follower;
        if self.drive.as_ref().is_some_and(Drive::driver_turned) {
            let length = self.length();
            lead.advance_preferring(&self.graph, -length, |id| self.trail.contains(&id));
            lead.turn_round();
        }
        let answer = match self.signals.as_mut()?.request_pass(lead)? {
            true => "permission to pass the signal at danger asked for",
            false => "the signal ahead is not at danger",
        };
        Some(answer.to_owned())
    }

    fn throw_points(&mut self, behind: bool) -> Option<String> {
        /// How far to look for points, metres.
        const REACH: f32 = 2000.0;
        let turned = self.drive.as_ref().is_some_and(Drive::driver_turned);
        let towards_front = behind == turned;
        let mut place = self.follower;
        if !towards_front {
            let length = self.length();
            place.advance_preferring(&self.graph, -length, |id| self.trail.contains(&id));
            place.turn_round();
        }
        let (junction, before) = self.graph.next_points(place, REACH)?;
        let state = self.graph.throw(junction)?;
        if let Some(signals) = &mut self.signals {
            signals.set_points(junction, state);
        }
        // Behind the train, the way back is now the way the points are set.
        if !towards_front && let Some(index) = self.trail.iter().position(|&id| id == before) {
            self.trail.drain(..index);
        }
        self.line = None;
        let which = if behind { "behind" } else { "ahead" };
        Some(format!("points {which} switched"))
    }

    fn advance(&mut self, seconds: f64) {
        self.advance_front(seconds);
        if self.trail.last() != Some(&self.follower.ribbon) {
            self.trail.push(self.follower.ribbon);
            if self.trail.len() > 64 {
                self.trail.remove(0);
            }
        }
        self.run_signals(seconds);
        self.move_nodes();
        self.place_cars();
    }

    fn advance_front(&mut self, seconds: f64) {
        let slope = self.slope();
        let bogie_slopes: Vec<Vec<f32>> = self
            .cars
            .iter()
            .map(|car| {
                if car.slopes.is_empty() {
                    vec![slope]
                } else {
                    car.slopes.clone()
                }
            })
            .collect();
        let positions: Vec<_> = self
            .cars
            .iter()
            .enumerate()
            .filter_map(|(index, car)| {
                let Placement { position, axes } = car.place?;
                Some((
                    index,
                    [position.x as f32, position.y as f32, position.z as f32],
                    axes,
                ))
            })
            .collect();
        let under = self.under();
        let line = self.scripts_line();
        if let Some(drive) = &mut self.drive {
            drive.set_track(under);
            if let Some((profile, places, train)) = line {
                drive.set_line(profile, places, train);
            }
            for (index, position, axes) in positions {
                drive.set_place(index, position, axes);
            }
            drive.set_bogie_slopes(bogie_slopes);
            let moved = drive.advance(seconds, slope);
            if let Some((_, since)) = &mut self.line {
                *since += moved as f32;
            }
            if move_front(&mut self.follower, &self.graph, &self.trail, moved as f32) > 0.0 {
                // The buffers.
                drive.halt();
            }
            return;
        }
        let left = move_front(
            &mut self.follower,
            &self.graph,
            &self.trail,
            (self.speed * seconds) as f32,
        );
        if left > 0.0 {
            // The end of the track: go back the way it came.
            self.follower.turn_round();
        }
    }

    /// Puts what the animations and controls changed on the models of the cars and the cab.
    fn move_nodes(&mut self) {
        let Some(drive) = &mut self.drive else { return };
        for (vehicle, update) in drive.take_updates() {
            let Some(car) = self.cars.get_mut(vehicle) else {
                continue;
            };
            if let Some(model) = car.model.and_then(|index| self.models.get(index)) {
                let pose = car.pose.get_or_insert_with(|| model.rest_pose());
                animate::apply(model, pose, &update);
            }
            if vehicle != self.driver {
                continue;
            }
            if let Some((cab, _)) = &self.cab {
                let pose = self.cab_pose.get_or_insert_with(|| cab.rest_pose());
                animate::apply_cab(cab, pose, &update);
            }
            for part in &mut self.cab_parts {
                animate::apply_part(&part.model, &mut part.pose, &part.name, &update);
            }
        }
    }

    /// The rise per metre of track under the train in the direction it faces, from the height
    /// a bogie's axle spacing either side of the middle. 0 where the track is not known.
    fn slope(&self) -> f32 {
        const HALF_SPACING: f32 = 1.3;
        let Some((curves, heights)) = self.shapes.get(&self.follower.ribbon) else {
            return 0.0;
        };
        let height = |at| world::point_at(curves, heights, at);
        let at = self.follower.at;
        let (Some(back), Some(front)) = (height(at - HALF_SPACING), height(at + HALF_SPACING))
        else {
            return 0.0;
        };
        let run = front.at - back.at;
        if run < 0.5 {
            return 0.0;
        }
        let rise = ((front.position[1] - back.position[1]) as f32) / run;
        if self.follower.forward { rise } else { -rise }
    }

    /// The line for the scripts, each vehicle's front and rear on it, and the train's.
    fn scripts_line(&mut self) -> Option<(Rc<TrackProfile>, Places, (f32, f32))> {
        let length = self.drive.as_ref()?.length();
        let stale = |(_, since): &(Rc<TrackProfile>, f32)| since.abs() >= LINE_STALE;
        if self.line.as_ref().is_none_or(stale) {
            let line = Line {
                graph: &self.graph,
                properties: &self.properties,
                rules: &self.rules,
                metric: self.metric,
                secondary: self.secondary,
            };
            let shapes = &self.shapes;
            let profile = line.profile(self.follower, length, &self.trail, |ribbon, at| {
                shapes
                    .get(&ribbon)
                    .map_or(0.0, |(curves, _)| world::signed_curvature_at(curves, at))
            });
            self.line = Some((Rc::new(profile), 0.0));
        }
        let (profile, since) = self.line.as_ref()?;
        let places = self
            .cars
            .iter()
            .map(|car| {
                let front = since - (car.behind - car.length / 2.0);
                let rear = front - car.length;
                if car.flipped {
                    (rear, front)
                } else {
                    (front, rear)
                }
            })
            .collect();
        Some((profile.clone(), places, (since - length, *since)))
    }

    /// What the track under the driven train is like, for its sounds.
    fn under(&mut self) -> Under {
        let Some(drive) = &self.drive else {
            return Under::default();
        };
        let back = |behind: f32| {
            let mut follower = self.follower;
            follower.advance_preferring(&self.graph, -behind, |id| self.trail.contains(&id));
            follower
        };
        let curvatures = drive
            .bogie_places()
            .iter()
            .map(|&behind| {
                let follower = back(behind);
                self.shapes
                    .get(&follower.ribbon)
                    .map_or(0.0, |(curves, _)| world::curvature_at(curves, follower.at))
            })
            .collect();
        let length = drive.length();
        let ends =
            [back(0.0), back(length)].map(|follower| self.track_sounds.at(&self.graph, &follower));
        Under { ends, curvatures }
    }

    /// The stretches of ribbon the train stands on.
    fn spans(&self) -> Vec<(Guid, f32, f32)> {
        let mut rearwards = self.follower;
        rearwards.forward = !rearwards.forward;
        let mut spans = Vec::new();
        walk(
            &self.graph,
            rearwards,
            self.length().max(1.0),
            |id| self.trail.contains(&id),
            |ribbon, a, b, _| spans.push((ribbon, a.min(b), a.max(b))),
        );
        spans
    }

    /// Metres from the leading end to a marker, the way the driver faces; 0 once the train
    /// is on it and `None` if the points do not lead there.
    fn distance_to(&self, marker: &[(Guid, f32, f32)]) -> Option<f32> {
        let on = self.spans().iter().any(|&(r, a, b)| {
            marker
                .iter()
                .any(|&(ribbon, from, to)| r == ribbon && a <= to && b >= from)
        });
        if on {
            return Some(0.0);
        }
        let mut lead = self.follower;
        if self.drive.as_ref().is_some_and(Drive::driver_turned) {
            lead.advance_preferring(&self.graph, -self.length(), |id| self.trail.contains(&id));
            lead.forward = !lead.forward;
        }
        let mut found = None;
        walk(
            &self.graph,
            lead,
            STOP_REACH,
            |_| false,
            |ribbon, a, b, covered| {
                if found.is_some() {
                    return;
                }
                found = marker
                    .iter()
                    .filter(|&&(r, from, to)| r == ribbon && a.min(b) <= to && a.max(b) >= from)
                    .map(|&(_, from, to)| covered + (a.clamp(from, to) - a).abs())
                    .reduce(f32::min);
            },
        );
        found
    }

    /// What the HUD shows of the line: the train, and what is ahead the way it goes.
    fn line(&self) -> hud::Track {
        let Some(drive) = &self.drive else {
            return hud::Track::default();
        };
        let reading_speed = drive.gauges().speed;
        // Standing still, the way the driver faces.
        let backwards = reading_speed < -0.1 || (reading_speed <= 0.1 && drive.driver_turned());
        let length = drive.length().max(1.0);
        // The end that leads, facing the way the train goes.
        let mut lead = self.follower;
        if backwards {
            lead.advance_preferring(&self.graph, -length, |id| self.trail.contains(&id));
            lead.forward = !lead.forward;
        }
        let cars = self
            .cars
            .iter()
            .enumerate()
            .map(|(index, car)| {
                let start = car.behind - car.length / 2.0;
                let behind = if backwards {
                    length - start - car.length
                } else {
                    start
                };
                hud::Blob {
                    behind,
                    length: car.length,
                    driven: index == self.driver,
                }
            })
            .collect();
        // Further the faster it goes, as the game's display zooms out.
        let reach = (reading_speed.abs() as f32 * 90.0)
            .max(length * 3.0)
            .clamp(800.0, 5000.0);
        // The lowest limit anywhere under the train, so that a higher one counts once the rear
        // is past it (spec: track, rule 2a).
        let mut limit: Option<i32> = None;
        let mut behind = 0.0;
        while behind <= length {
            let mut follower = lead;
            follower.advance_preferring(&self.graph, -behind, |id| self.trail.contains(&id));
            if let Some(here) = self.limit_at(&follower) {
                limit = Some(limit.map_or(here, |limit| limit.min(here)));
            }
            behind += SAMPLE;
        }
        let aspect = |object| self.signals.as_ref().and_then(|s| s.aspect(object));
        let marks = marks_ahead(
            &self.graph,
            &self.properties,
            &self.rules,
            lead,
            self.limit_at(&lead),
            self.secondary,
            reach,
            aspect,
        );
        let gradient = self.slope() * if backwards { -100.0 } else { 100.0 };
        let mut middle = self.follower;
        middle.advance_preferring(&self.graph, -length / 2.0, |id| self.trail.contains(&id));
        let curvature = self.shapes.get(&middle.ribbon).map_or(0.0, |(curves, _)| {
            let bend = world::curvature_at(curves, middle.at);
            if middle.forward { bend } else { -bend }
        });
        hud::Track {
            cars,
            length,
            reach,
            marks,
            limit,
            gradient,
            curvature,
        }
    }

    fn limit_at(&self, place: &TrackFollower) -> Option<i32> {
        limit_at(&self.properties, &self.rules, place, self.secondary)
    }

    /// The track `behind` metres behind the front of the train: the point, and the way a car
    /// there faces.
    fn on_track(&self, behind: f32, flipped: bool) -> Option<(DVec3, Vec3)> {
        let mut follower = self.follower;
        if behind != 0.0 {
            follower.advance_preferring(&self.graph, -behind, |id| self.trail.contains(&id));
        }
        let (curves, heights) = self.shapes.get(&follower.ribbon)?;
        let point = world::point_at(curves, heights, follower.at)?;
        let [dx, dz] = point.direction;
        // Facing backwards along a ribbon is the other way round on the map. A flipped car
        // faces the other way again.
        let sign = if follower.forward != flipped {
            1.0
        } else {
            -1.0
        };
        let [x, y, z] = point.position;
        Some((DVec3::new(x, y, z), Vec3::new(dx * sign, 0.0, dz * sign)))
    }

    /// Where a car stands and how far each of its bogies is turned: on its axles, or for one
    /// without bogies, on the track under its middle.
    fn stand(&self, car: &TrainCar) -> Option<Stood> {
        let ahead = if car.flipped { -1.0 } else { 1.0 };
        let bogies: Option<Vec<_>> = car
            .gear
            .bogies
            .iter()
            .enumerate()
            .map(|(index, bogie)| {
                let previous = car.frames.get(index).copied().flatten();
                let frame = place::bogie(bogie, previous, |offset| {
                    let behind = car.origin - ahead * (bogie.pivot + offset);
                    let (position, tangent) = self.on_track(behind, car.flipped)?;
                    // The route's cant is not read yet.
                    Some(place::Axle {
                        position,
                        tangent,
                        cant: 0.0,
                    })
                })?;
                Some((bogie, frame))
            })
            .collect();
        if let Some(bogies) = bogies.filter(|bogies| !bogies.is_empty()) {
            let body = place::body(&bogies)?;
            let yaws = bogies.iter().map(|(_, frame)| place::yaw(frame, &body));
            let slopes = bogies
                .iter()
                .map(|(bogie, frame)| self.bogie_slope(car, bogie, frame))
                .collect();
            return Some(Stood {
                place: body,
                yaws: yaws.collect(),
                frames: bogies.iter().map(|(_, frame)| Some(*frame)).collect(),
                slopes,
            });
        }
        let (position, forward) = self.on_track(car.origin, car.flipped)?;
        let axes = Mat3::from_cols(Vec3::new(forward.z, 0.0, -forward.x), Vec3::Y, forward);
        Some(Stood {
            place: Placement { position, axes },
            yaws: Vec::new(),
            frames: Vec::new(),
            slopes: Vec::new(),
        })
    }

    /// The rise per metre between a bogie's first two axles, in the direction the train runs:
    /// 0 for a bogie with fewer than two (spec: Gradient). The pose already runs along them.
    fn bogie_slope(&self, car: &TrainCar, bogie: &place::Bogie, frame: &place::Frame) -> f32 {
        let _ = self;
        if bogie.axles.len() < 2 {
            return 0.0;
        }
        let rise = frame.axes.z_axis.y;
        if car.flipped { -rise } else { rise }
    }

    /// Works out where every car stands, and turns the bogies of their models. A car that
    /// cannot be placed stays where it was.
    fn place_cars(&mut self) {
        let stands: Vec<_> = self.cars.iter().map(|car| self.stand(car)).collect();
        for (car, stand) in self.cars.iter_mut().zip(stands) {
            let Some(Stood {
                place,
                yaws,
                frames,
                slopes,
            }) = stand
            else {
                continue;
            };
            car.place = Some(place);
            car.frames = frames;
            car.slopes = slopes;
            let Some(model) = car.model.and_then(|index| self.models.get(index)) else {
                continue;
            };
            let mut turned = false;
            for (bogie, yaw) in car.gear.bogies.iter().zip(yaws) {
                if model.has_node(&bogie.geometry) {
                    let pose = car.pose.get_or_insert_with(|| model.rest_pose());
                    let turn = Some(Quat::from_rotation_y(yaw));
                    turned |= model.pose_node(pose, &bogie.geometry, None, turn, None);
                }
            }
            if let Some(pose) = car.pose.as_mut().filter(|_| turned) {
                model.solve(pose);
            }
        }
    }

    /// The vehicles as the cameras see them, front to back.
    fn camera_vehicles(&self) -> Vec<camera::Vehicle> {
        let vehicle = |index: usize, car: &TrainCar| {
            let [centre, width, length] = car.gear.collision;
            let driven = self.drive.as_ref().filter(|_| index == self.driver);
            Some(camera::Vehicle {
                place: car.place?,
                centre,
                width,
                length,
                ends: car.gear.ends,
                cab: driven.and_then(Drive::cab),
                passenger: car.views.passenger,
                head_out: car.views.head_out,
            })
        };
        let Some(driver) = self
            .cars
            .get(self.driver)
            .and_then(|car| vehicle(self.driver, car))
        else {
            return Vec::new();
        };
        // A car that cannot be placed stands in for itself with no box, so that the others
        // keep their numbers.
        self.cars
            .iter()
            .enumerate()
            .map(|(index, car)| {
                vehicle(index, car).unwrap_or(camera::Vehicle {
                    length: 0.0,
                    ends: [[0.0; 2]; 2],
                    cab: None,
                    passenger: None,
                    head_out: None,
                    ..driver
                })
            })
            .collect()
    }

    /// Metres per second, positive towards the front.
    fn signed_speed(&mut self) -> f32 {
        match &mut self.drive {
            Some(drive) => drive.gauges().speed as f32,
            None => self.speed as f32,
        }
    }

    /// Metres from the front of the train to its rear.
    fn length(&self) -> f32 {
        self.cars
            .last()
            .map_or(0.0, |car| car.behind + car.length / 2.0)
    }

    /// The model seen from inside in this view, if the camera is in one that has been loaded.
    fn interior(&self, (car, cab): (usize, bool)) -> Option<&GpuModel> {
        if cab {
            return self.cab.as_ref().map(|(model, _)| model);
        }
        let path = self.cars.get(car)?.views.interior.as_ref()?;
        self.interiors.get(path)?.as_ref()
    }

    /// Reads the inside of a passenger vehicle the first time it is looked from.
    fn load_interior(&mut self, car: usize, renderer: &mut Renderer) {
        let Some(path) = self.cars.get(car).and_then(|c| c.views.interior.clone()) else {
            return;
        };
        self.interiors.entry(path).or_insert_with_key(|path| {
            open_model(path, &[], renderer)
                .inspect_err(|error| eprintln!("{error}"))
                .ok()
                .map(|(model, _)| model)
        });
    }

    /// Where each coupler model stands, in the order of `couplers.models`.
    fn coupler_places(&self) -> Vec<Vec<Placement>> {
        let cars: Vec<_> = self
            .cars
            .iter()
            .map(|car| {
                Some(coupler::Car {
                    place: car.place?,
                    flipped: car.flipped,
                    ends: &car.ends,
                })
            })
            .collect();
        coupler::places(self.couplers.models.len(), &cars)
    }

    /// Where the driven car stands.
    fn driver_placement(&self) -> Option<Placement> {
        self.cars.get(self.driver)?.place
    }

    /// Where each model stands, in the order of `models`. The outside of the car the camera is
    /// inside is left out.
    fn placements(
        &self,
        inside: Option<(usize, bool)>,
    ) -> (Vec<Vec<Placement>>, Vec<Vec<Option<&NodePose>>>) {
        let mut places = vec![Vec::new(); self.models.len()];
        let mut poses = vec![Vec::new(); self.models.len()];
        let hidden = inside
            .filter(|&inside| self.interior(inside).is_some())
            .map(|(car, _)| car);
        for (index, car) in self.cars.iter().enumerate() {
            if hidden == Some(index) {
                continue;
            }
            if let (Some(model), Some(place)) = (car.model, car.place) {
                places[model].push(place);
                poses[model].push(car.pose.as_ref());
            }
            let Some(parent) = car.place else { continue };
            for text in &car.text_models {
                let Some(model) = text.model else { continue };
                let matrix = text.matrix;
                let offset = parent.axes * matrix.w_axis.truncate();
                places[model].push(Placement {
                    position: parent.position + DVec3::from(offset),
                    axes: parent.axes * Mat3::from_mat4(matrix),
                });
                poses[model].push(None);
            }
        }
        (places, poses)
    }
}

/// Metres between the places looked at along the line.
const SAMPLE: f32 = 10.0;

/// The primary or the secondary value of a limit; the primary one where there is no secondary.
pub(crate) fn pick(primary: i32, secondary: i32, slow: bool) -> i32 {
    if slow && secondary > 0 {
        secondary
    } else {
        primary
    }
}

/// The speed limit at `place` in the route's unit: one laid on the track, or else the default
/// of its track rules. `secondary` picks the value for freight (`ServiceClass` 4 to 7), falling
/// back to the primary one where there is no secondary.
fn limit_at(
    properties: &Properties,
    rules: &Rules,
    place: &TrackFollower,
    secondary: bool,
) -> Option<i32> {
    let covering = || {
        let properties = properties.get(&place.ribbon).into_iter().flatten();
        properties.filter(|p| p.from <= place.at && place.at <= p.to)
    };
    let laid = covering().find_map(|property| match property.kind {
        PropertyKind::SpeedLimit {
            primary,
            secondary: slow,
        } => Some(pick(primary, slow, secondary)).filter(|&v| v > 0),
        _ => None,
    });
    laid.or_else(|| {
        covering().find_map(|property| match &property.kind {
            PropertyKind::TrackRule(Some(id)) => rules
                .get(id)
                .map(|rules| pick(rules.primary, rules.secondary, secondary))
                .filter(|&v| v > 0),
            _ => None,
        })
    })
}

/// The signals and changes of speed limit within `reach` metres ahead of `from`, taking the
/// points as they are set.
/// Goes `reach` metres from `from` the way it faces, handing each stretch of ribbon gone
/// over to `visit`: the ribbon, where on it from and to, and the metres gone before it.
/// Ribbons `wanted` accepts are taken where the track branches, else the points are followed.
fn walk(
    graph: &TrackGraph,
    from: TrackFollower,
    reach: f32,
    wanted: impl Fn(Guid) -> bool,
    mut visit: impl FnMut(Guid, f32, f32, f32),
) {
    let mut place = from;
    let mut travelled = 0.0;
    while travelled < reach {
        let step = SAMPLE.min(reach - travelled);
        let before = place;
        let left = place.advance_preferring(graph, step, &wanted);
        let end = |forward, ribbon| {
            if forward {
                graph.length(ribbon).unwrap_or(0.0)
            } else {
                0.0
            }
        };
        if before.ribbon == place.ribbon {
            visit(place.ribbon, before.at, place.at, travelled);
        } else {
            let first = end(before.forward, before.ribbon);
            visit(before.ribbon, before.at, first, travelled);
            let entry = if place.forward {
                0.0
            } else {
                graph.length(place.ribbon).unwrap_or(0.0)
            };
            let covered = travelled + (first - before.at).abs();
            visit(place.ribbon, entry, place.at, covered);
        }
        if left > 0.0 {
            break;
        }
        travelled += step;
    }
}

#[allow(clippy::too_many_arguments)]
fn marks_ahead(
    graph: &TrackGraph,
    properties: &Properties,
    rules: &Rules,
    from: TrackFollower,
    mut limit: Option<i32>,
    secondary: bool,
    reach: f32,
    aspect: impl Fn(Guid) -> Option<i32>,
) -> Vec<(f32, hud::Mark)> {
    let mut marks = Vec::new();
    let mut place = from;
    let mut travelled = 0.0;
    while travelled < reach {
        let before = place;
        if place.advance(graph, SAMPLE) > 0.0 {
            break;
        }
        // The stretches of ribbon the step went over: (ribbon, from, to, facing forward).
        let end = |forward, ribbon| {
            if forward {
                graph.length(ribbon).unwrap_or(0.0)
            } else {
                0.0
            }
        };
        let stretches = if before.ribbon == place.ribbon {
            vec![(place.ribbon, before.at, place.at, place.forward)]
        } else {
            let entry = if place.forward {
                0.0
            } else {
                graph.length(place.ribbon).unwrap_or(0.0)
            };
            vec![
                (
                    before.ribbon,
                    before.at,
                    end(before.forward, before.ribbon),
                    before.forward,
                ),
                (place.ribbon, entry, place.at, place.forward),
            ]
        };
        let mut covered = travelled;
        for (ribbon, a, b, forward) in stretches {
            // Each signal that applies this way, where its head (link 0) is.
            for property in properties.get(&ribbon).into_iter().flatten() {
                let PropertyKind::Item {
                    class,
                    entity,
                    link,
                    forward: applies,
                    ..
                } = &property.kind
                else {
                    continue;
                };
                let passed = if forward {
                    a < property.from && property.from <= b
                } else {
                    b <= property.from && property.from < a
                };
                if class == "Signal" && *link == Some(0) && *applies == forward && passed {
                    let mark = hud::Mark::Signal(aspect(entity.id));
                    marks.push((covered + (property.from - a).abs(), mark));
                }
            }
            covered += (b - a).abs();
        }
        travelled += SAMPLE;
        let here = limit_at(properties, rules, &place, secondary);
        if here.is_some() && here != limit {
            marks.extend(here.map(|here| (travelled, hud::Mark::Limit(here))));
            limit = here;
        }
    }
    marks.sort_by(|a, b| a.0.total_cmp(&b.0));
    marks
}

/// The inside of the driven vehicle's cab, if it has one.
fn load_cab(drive: Option<&Drive>, renderer: &mut Renderer) -> Option<(GpuModel, PickMesh)> {
    let path = drive?.cab_model()?;
    open_model(path, &[], renderer)
        .map(|(gpu, model)| (gpu, PickMesh::new(&model)))
        .inspect_err(|error| eprintln!("{error}"))
        .ok()
}

/// The vehicle's children that are only seen from inside.
fn load_cab_parts(library: &Library, bytes: &[u8], renderer: &mut Renderer) -> Vec<CabPart> {
    crate::drive::cab_children(library, bytes)
        .into_iter()
        .filter_map(|(child, bytes, part)| {
            let (path, _) = library.find_model(part.geometry.as_deref()?)?;
            let model = crate::loader::open_text_model(&path, &[], renderer)
                .inspect_err(|error| eprintln!("{}: {error}", child.name))
                .ok()?;
            let set = |field| named_texture_set(library, &bytes, field).unwrap_or_default();
            Some(CabPart {
                name: child.name,
                matrix: Mat4::from_cols_array(&child.matrix),
                path,
                primary: set("PrimaryNamedTextureSet"),
                secondary: set("SecondaryNamedTextureSet"),
                texts: [None, None],
                pose: model.rest_pose(),
                model,
            })
        })
        .collect()
}

/// The ribbon in the middle of the route's track tiles that has curves, and its first curve.
fn start_ribbon(route: &Route) -> Result<(Guid, Curve)> {
    let mut tiles = route.tiles(Layer::Track)?;
    let middle = tiles.len() / 2;
    tiles.rotate_left(middle);
    for tile in tiles {
        let ribbons = route.track_curves(tile)?;
        if let Some((id, curves)) = ribbons.into_iter().find(|(_, curves)| !curves.is_empty()) {
            return Ok((id, curves[0]));
        }
    }
    Err("the route has no track".into())
}

/// Reads the digit-to-texture map from a blueprint's named texture set.
fn text_geometry(
    library: &Library,
    blueprint_bytes: &[u8],
) -> (HashMap<String, String>, Vec<TextModel>) {
    let object = world::ObjectBlueprint::read(blueprint_bytes).ok();
    let root_digits =
        named_texture_set(library, blueprint_bytes, "PrimaryNamedTextureSet").unwrap_or_default();
    let text_models = object
        .into_iter()
        .flat_map(|blueprint| blueprint.children)
        .filter_map(|child| {
            let child_bytes = library
                .read_blueprint(
                    &child.blueprint.provider,
                    &child.blueprint.product,
                    &child.blueprint.path,
                )?
                .ok()?;
            let child_blueprint = world::ObjectBlueprint::read(&child_bytes).ok()?;
            let geometry = child_blueprint.geometry.as_deref()?;
            let is_text = child.name.to_ascii_lowercase().contains("number")
                || geometry.to_ascii_lowercase().contains("number");
            if !is_text {
                return None;
            }
            let digits = named_texture_set(library, &child_bytes, "PrimaryNamedTextureSet")?;
            let (path, _) = library.find_model(geometry)?;
            Some(TextModel {
                name: child.name,
                matrix: Mat4::from_cols_array(&child.matrix),
                path,
                digits,
                text: None,
                model: None,
            })
        })
        .collect();
    (root_digits, text_models)
}

pub(crate) fn named_texture_set(
    library: &Library,
    blueprint_bytes: &[u8],
    field: &str,
) -> Option<HashMap<String, String>> {
    use serz::lookup::{Ids, list, text};

    let document = serz::read(blueprint_bytes).ok()??;
    let ids = Ids::new(&document.root);
    let blueprint = ids.object(&document.root, "Blueprint")?;
    // A digital clock keeps its sets with the component that updates it.
    let render = ids
        .object(blueprint, "RenderComponent")
        .or_else(|| ids.object(blueprint, "UpdateComponent"))?;
    let named = ids.object(render, field)?;
    let set = ids.object(named, "BlueprintSetID")?;
    let provider = text(set, "Provider")?;
    let product = text(set, "Product")?;
    let path = text(named, "BlueprintID")?;
    if provider.is_empty() || product.is_empty() || path.is_empty() {
        return None;
    }
    let bytes = library.read_blueprint(provider, product, path)?.ok()?;
    let document = serz::read(&bytes).ok()??;
    let ids = Ids::new(&document.root);
    let blueprint = ids.object(&document.root, "Blueprint")?;
    let entries = list(blueprint, "TextureEntry")?;
    Some(
        ids.objects(entries)
            .filter_map(|entry| {
                Some((
                    text(entry, "TextureName")?.to_owned(),
                    text(entry, "TextureID")?.to_owned(),
                ))
            })
            .collect(),
    )
}

fn route_metric(route: &Route) -> bool {
    route.properties.origin.is_some_and(|at| !uses_miles(at))
}

/// Whether a route at this latitude and longitude signs its speeds in miles per hour: Great
/// Britain and the contiguous United States. ASSUMPTION(Q63): the files do not say.
fn uses_miles([latitude, longitude]: [f32; 2]) -> bool {
    let within = |south: f32, north: f32, west: f32, east: f32| {
        (south..north).contains(&latitude) && (west..east).contains(&longitude)
    };
    within(49.8, 61.0, -8.7, 1.8) || within(24.0, 49.5, -125.0, -66.0)
}

/// What the workers read from.
struct Source {
    route: Route,
    style: GroundStyle,
    loader: Loader,
    /// What stands beside the track, by tile.
    trackside: OnceLock<HashMap<Tile, Vec<Entity>>>,
    /// The ribbons of the track network, by id.
    ribbons: OnceLock<(HashMap<Guid, Ribbon>, TrackGraph, Vec<Motor>)>,
    /// Where track lines run into each other.
    junctions: OnceLock<Junctions>,
    terrain: Cache<Terrain>,
    mixes: Cache<GroundMix>,
}

impl Source {
    /// The height of the ground.
    fn height(&self, position: DVec3) -> Option<f64> {
        let terrain = self.terrain(tile_at(position))?;
        let sample = |metres: f64| {
            let inside = metres.rem_euclid(f64::from(TILE_SIZE)) as f32;
            ((inside / Terrain::SPACING) as usize).min(Terrain::SIZE - 1)
        };
        Some(
            terrain
                .height(sample(position.x), sample(position.z))
                .into(),
        )
    }
}

/// Files of one kind by tile. `None` where there is none.
type Cache<T> = Mutex<HashMap<Tile, Option<Arc<T>>>>;

impl RouteView {
    /// Tiles handed to the GPU in one frame at most, so that frames stay short.
    const UPLOADS: usize = 2;

    pub fn open(args: &Args, renderer: &mut Renderer) -> Result<Self> {
        let (folder, distance) = (std::path::absolute(&args.path)?, args.distance);
        // <RailWorks>/Content/Routes/<id>
        let root = folder
            .ancestors()
            .nth(3)
            .ok_or("the route is not in a game folder")?;
        let library = Arc::new(Library::new(root.join("Assets")));
        let route = Route::open(&folder)?;
        println!("{}", route.properties.name.any());
        let metric = route_metric(&route);
        let style = ground_style(&library, route.properties.terrain.as_ref())?;
        let pictures = ground_pictures(&library, &style);
        let train = args
            .train
            .as_deref()
            .map(|path| Train::new(args, path, &route, &library, renderer))
            .transpose()?;
        let source = Arc::new(Source {
            route,
            style,
            loader: Loader::new(library.clone(), renderer.uploader().clone()),
            trackside: OnceLock::new(),
            ribbons: OnceLock::new(),
            junctions: OnceLock::new(),
            terrain: Mutex::default(),
            mixes: Mutex::default(),
        });
        let workers = {
            let source = source.clone();
            Workers::new(move |job| match job {
                Job::Ground(tile) => Done::Ground(source.ground(tile)),
                Job::Scenery(tile) => {
                    let (objects, blades, sounds) = source.scenery(tile);
                    Done::Scenery(objects, blades, sounds)
                }
            })
        };
        let surroundings = Surroundings::new(&library, &source.route.properties, 12.0 * 3600.0);
        load_reflection(renderer, root);
        Ok(Self {
            ground: Ground::new(renderer, &pictures),
            ground_tiles: HashMap::new(),
            scenery_tiles: HashMap::new(),
            blades: HashMap::new(),
            crowd: Crowd::default(),
            clock: 0.0,
            workers,
            source,
            distance,
            chosen_at: None,
            train,
            inside: None,
            midnight_offset: 12.0 * 3600.0,
            scenario: None,
            task: None,
            popups: Popups::default(),
            metric,
            surroundings,
            library,
        })
    }

    pub fn library(&self) -> &Library {
        &self.library
    }

    /// How far to see, metres.
    pub fn set_distance(&mut self, distance: f64) {
        if self.distance != distance {
            self.distance = distance;
            self.chosen_at = None;
        }
    }

    /// The game's folder, which holds `Assets`.
    pub fn game_folder(&self) -> &Path {
        self.library.root().parent().unwrap_or(Path::new(""))
    }

    /// Takes the time of day, season, weather and points of the scenario in `folder`.
    pub fn start_scenario(&mut self, folder: &Path, season: Option<&str>) -> Result<()> {
        let scenario = world::Scenario::open(folder)?;
        let player = scenario.player().cloned();
        let mut properties = scenario.properties;
        if let Some(season) = season {
            season.clone_into(&mut properties.season);
        }
        self.midnight_offset = f64::from(properties.start_time) - self.clock;
        self.surroundings.start_scenario(&self.library, &properties);
        self.scenario = Some(Started {
            folder: folder.to_owned(),
            junctions: scenario.junctions,
            player,
            added: scenario.network.added,
            words: Words::open(self.source.route.folder(), folder),
        });
        Ok(())
    }

    /// Makes the time of day now `seconds` after midnight.
    pub fn set_time_of_day(&mut self, seconds: u32) {
        self.midnight_offset = f64::from(seconds) - self.clock;
    }

    /// Lets the train's scripts and sounds know about the time and weather `seconds` ago, and
    /// passes on what the scripts ask of the weather.
    fn tell_train(&mut self, seconds: f64) {
        let time = self.midnight_offset + self.clock - seconds;
        let season = self.surroundings.season();
        let conditions = *self.surroundings.conditions();
        if let Some(drive) = self.train.as_mut().and_then(|train| train.drive.as_mut())
            && let Some(chain) = drive.set_surroundings(time, season, &conditions)
        {
            self.surroundings.set_chain(&chain);
        }
    }

    /// What the HUD shows, if a train is driven.
    pub fn situation(&self) -> Option<hud::Situation> {
        let train = self.train.as_ref()?;
        Some(hud::Situation {
            clock: self.midnight_offset + self.clock,
            metric: self.metric,
            reading: train.drive.as_ref()?.reading(),
            track: train.line(),
        })
    }

    /// Puts a train on the spawn point, replacing any there, and drives it.
    pub fn spawn(
        &mut self,
        renderer: &mut Renderer,
        train: &fleet::Train,
        spawn: &SpawnPoint,
        throttle: f32,
    ) -> Result<()> {
        self.put(renderer, train, Stand::Spawn(spawn), throttle)
    }

    /// Drives the train the scenario started has placed for the player.
    pub fn drive_placed(&mut self, renderer: &mut Renderer, throttle: f32) -> Result<()> {
        let consist = self
            .scenario
            .as_ref()
            .and_then(|scenario| scenario.player.clone())
            .ok_or("the scenario has no train for the player")?;
        let train = fleet::placed(&self.library, &consist)?;
        self.put(renderer, &train, Stand::Placed(&consist), throttle)?;
        // ASSUMPTION(Q79): in neutral, so that the vehicle's script sees the driver choose a
        // direction; some give no power for a reverser that was never moved.
        if let Some(drive) = self.drive_mut() {
            drive.set_control("Reverser", 0.0);
        }
        self.task = self.task_of(&consist);
        Ok(())
    }

    /// The timetable of the driver of `consist` and where its places are.
    fn task_of(&self, consist: &Consist) -> Option<Task> {
        let driver = consist.driver.as_ref()?;
        let train = self.train.as_ref()?;
        let added = self.scenario.iter().flat_map(|scenario| &scenario.added);
        let properties = train
            .properties
            .iter()
            .flat_map(|(ribbon, list)| list.iter().map(move |property| (ribbon, property)))
            .chain(added.map(|(ribbon, property)| (ribbon, property)));
        let mut markers = Markers::new();
        for (ribbon, property) in properties {
            if let PropertyKind::Item {
                label: Some(label), ..
            } = &property.kind
            {
                let (from, to) = (property.from, property.to);
                markers.entry(label.clone()).or_default().push((
                    *ribbon,
                    from.min(to),
                    from.max(to),
                ));
            }
        }
        let mut instructions = driver.instructions.clone();
        for instruction in &mut instructions {
            instruction.targets.retain(|target| {
                let known = markers.contains_key(&target.entity);
                if !known {
                    eprintln!("the route has no marker {:?}; left out", target.entity);
                }
                known
            });
        }
        Some(Task {
            timetable: Timetable::new(&instructions),
            markers,
        })
    }

    /// Moves the timetable on and takes the messages of the scripts.
    fn run_scenario(&mut self, seconds: f64) {
        let Some(scenario) = &self.scenario else {
            return;
        };
        let Some(train) = &mut self.train else {
            return;
        };
        let outcomes = match &mut self.task {
            Some(task) => {
                let spans = train.spans();
                let stopped = train.signed_speed().abs() < 0.1;
                let markers = &task.markers;
                let on = |name: &str| {
                    markers.get(name).is_some_and(|marker| {
                        marker.iter().any(|&(ribbon, from, to)| {
                            spans
                                .iter()
                                .any(|&(r, a, b)| r == ribbon && a <= to && b >= from)
                        })
                    })
                };
                let doors_open = train.drive.as_ref().and_then(Drive::doors_open);
                task.timetable.update(
                    seconds,
                    &Observation {
                        stopped,
                        on: &on,
                        doors_open,
                    },
                )
            }
            None => Vec::new(),
        };
        let Some(drive) = &mut train.drive else {
            return;
        };
        for outcome in outcomes {
            match outcome {
                Outcome::Event(name) => drive.raise_event(&name),
                Outcome::Message(text) => {
                    let mut popup = scenario.words.popup("", text.any());
                    popup.left = Some(8.0);
                    self.popups.push(popup);
                }
            }
        }
        for message in drive.take_messages() {
            let mut popup = scenario.words.popup(&message.title, &message.text);
            popup.left = (message.seconds > 0.0).then(|| f64::from(message.seconds));
            popup.pause = message.pause;
            popup.alert = message.kind == MessageKind::Alert;
            popup.event = message.event;
            self.popups.push(popup);
        }
    }

    /// The key that closes the message shown. False if there was none.
    pub fn close_message(&mut self) -> bool {
        let Some(event) = self.popups.close() else {
            return false;
        };
        if let Some(event) = event
            && let Some(drive) = self.drive_mut()
        {
            drive.raise_event(&event);
        }
        true
    }

    /// Closes the message if `at`, pixels from the top left, is on its button.
    pub fn click_message(&mut self, at: [f32; 2]) -> bool {
        self.popups.on_close(at) && self.close_message()
    }

    /// The next stop and the message shown.
    pub fn draw_scenario(
        &mut self,
        overlay: &mut Overlay,
        renderer: &Renderer,
        size: (u32, u32),
        hud: bool,
    ) {
        let scale = Ui::scale(size.1);
        if hud
            && let Some(task) = &self.task
            && let Some(train) = &self.train
        {
            let doors = train.drive.as_ref().and_then(Drive::door_key);
            if let Some(objective) = task.timetable.objective(doors) {
                let distance = task
                    .markers
                    .get(&objective.entity)
                    .and_then(|marker| train.distance_to(marker))
                    .map(|metres| {
                        if metres <= 0.0 {
                            "Here".to_owned()
                        } else {
                            dash::distance(metres, self.metric)
                        }
                    });
                Popups::draw_next(
                    overlay,
                    scale,
                    &Next {
                        action: objective.action,
                        place: objective.place,
                        doing: objective.doing,
                        distance,
                        due: objective.due,
                    },
                );
            }
        }
        self.popups.draw(overlay, renderer, size, scale);
    }

    fn put(
        &mut self,
        renderer: &mut Renderer,
        train: &fleet::Train,
        stand: Stand<'_>,
        throttle: f32,
    ) -> Result<()> {
        self.task = None;
        self.popups.clear();
        // The scenery is gathered again, so that the new signals can dress theirs.
        self.chosen_at = None;
        let saves = self
            .scenario
            .as_ref()
            .map_or(&[][..], |scenario| &scenario.junctions);
        self.train = Some(Train::standing(
            &self.source.route,
            &self.library,
            renderer,
            train,
            stand,
            saves,
            throttle,
        )?);
        // Freight drivers (`ServiceClass` 4 to 7) are held to the secondary limits.
        if let Some(train) = &mut self.train {
            train.secondary = match stand {
                Stand::Placed(consist) => consist
                    .driver
                    .as_ref()
                    .is_some_and(|driver| (4..=7).contains(&driver.service_class)),
                Stand::Spawn(_) => false,
            };
        }
        // Told the time and weather first, so that the scenario script sees them as it starts.
        self.tell_train(0.0);
        if let Some(scenario) = &self.scenario
            && let Some(drive) = self.train.as_mut().and_then(|train| train.drive.as_mut())
        {
            drive.load_scenario_script(&scenario.folder);
        }
        Ok(())
    }

    /// A place to start: above the track in the middle of the route.
    pub fn start(&self) -> Result<(DVec3, f32)> {
        let (_, curve) = start_ribbon(&self.source.route)?;
        let [x, z] = curve.start.metres();
        let mut position = DVec3::new(x, 0.0, z);
        let yaw = curve.direction[0].atan2(curve.direction[1]);
        position.y = self.height(position).unwrap_or(0.0) + 30.0;
        Ok((position, yaw))
    }

    /// Throws the next points ahead of the driven train, or behind it, as the driver sees it.
    /// Returns what to tell the player, if anything was done.
    pub fn throw_points(&mut self, behind: bool) -> Option<String> {
        self.train.as_mut()?.throw_points(behind)
    }

    /// Asks to pass the next signal at danger. Returns what to tell the player.
    pub fn request_pass(&mut self) -> Option<String> {
        self.train.as_mut()?.request_pass()
    }

    /// The height of the ground.
    pub fn height(&self, position: DVec3) -> Option<f64> {
        self.source.height(position)
    }

    pub fn advance(&mut self, seconds: f64) {
        self.popups.advance(seconds);
        // A message may hold the game until it is closed.
        if self.popups.pausing() {
            return;
        }
        self.clock += seconds;
        let time = self.midnight_offset + self.clock;
        self.surroundings.update(time.rem_euclid(86400.0) as f32);
        self.tell_train(seconds);
        self.crowd.advance(seconds as f32);
        self.crowd.set_time(time, &self.source.loader);
        if let Some(train) = &mut self.train {
            train.advance(seconds);
            if let Some(signals) = &mut train.signals {
                signals.dress_changed(&mut self.crowd);
            }
            for blade in self.blades.values_mut().flatten() {
                blade.advance(&train.graph, seconds as f32);
            }
        }
        self.run_scenario(seconds);
    }

    /// The driver's controls and instruments, if the train is driven.
    pub fn drive_mut(&mut self) -> Option<&mut Drive> {
        self.train.as_mut()?.drive.as_mut()
    }

    /// Speed and levers, if the train is driven.
    pub fn status(&self) -> Option<String> {
        Some(self.train.as_ref()?.drive.as_ref()?.status())
    }

    pub fn debug_lines(&self) -> Option<Vec<String>> {
        Some(self.train.as_ref()?.drive.as_ref()?.debug_lines())
    }

    /// Where the camera in use is after `seconds`. The vehicle it is inside, if any, is drawn
    /// from there.
    pub fn camera(&mut self, rig: &mut Rig, seconds: f32, held: camera::Held) -> Camera {
        let speed = self.train.as_mut().map_or(0.0, Train::signed_speed);
        let source = &self.source;
        let ground = |at| source.height(at);
        let train = self.train.as_ref();
        let vehicles = train.map(Train::camera_vehicles).unwrap_or_default();
        let driver = train.map_or(0, |train| train.driver);
        let track = |front: bool, beyond: f32| {
            let train = train?;
            let behind = if front {
                -beyond
            } else {
                train.length() + beyond
            };
            train.on_track(behind, false)
        };
        let crowd = &self.crowd;
        let sees = |from: DVec3, to: DVec3| {
            // The land first, looked at every few metres, then what stands on it.
            let steps = (from.distance(to) / 5.0).ceil().max(1.0) as u32;
            let clear = (1..steps).all(|step| {
                let at = from.lerp(to, f64::from(step) / f64::from(steps));
                ground(at).is_none_or(|height| height <= at.y)
            });
            clear && !crowd.blocks(from, to)
        };
        let scene = camera::Scene {
            vehicles: &vehicles,
            driver,
            speed,
            ground: &ground,
            track: &track,
            sees: &sees,
        };
        let camera = rig.update(seconds, held, Some(&scene));
        self.inside = rig.inside(driver);
        camera
    }

    /// The node of the cab model at the point `at` of the picture from `camera` (0 to 1 from
    /// the left and from the bottom), with the cab posed as it is drawn.
    pub fn cab_node(&self, camera: &Camera, at: [f32; 2], aspect: f32) -> Option<&str> {
        /// How far the game's pointing ray reaches.
        const REACH: f32 = 50.0;
        let train = self.train.as_ref()?;
        let (model, mesh) = train.cab.as_ref()?;
        let place = train.driver_placement()?;
        let into = place.axes.inverse();
        let origin = into * (camera.position - place.position).as_vec3();
        let direction = (into * camera.ray(at[0], at[1], aspect)).normalize();
        let pose = train.cab_pose.as_ref();
        mesh.pick(origin, direction, REACH, |node| {
            model.node_matrix(node, pose)
        })
    }

    /// Loads what the camera needs. With `wait`, only returns when all of it is there.
    pub fn update(&mut self, renderer: &mut Renderer, camera: &Camera, wait: bool) {
        let here = tile_at(camera.position);
        let mut scenery_changed = false;
        if self.chosen_at != Some(here) {
            self.choose(here);
            scenery_changed = true;
        }
        let mut uploads = 0;
        while wait || uploads < Self::UPLOADS {
            let done = if wait {
                self.workers.wait()
            } else {
                self.workers.take()
            };
            let Some((job, done)) = done else { break };
            uploads += 1;
            let (Job::Ground(tile) | Job::Scenery(tile)) = job;
            if !self.is_near(tile, here, 1.0) {
                continue;
            }
            match done {
                Done::Ground(data) => {
                    let uploaded = data.map(|data| self.ground.tile(renderer, tile, &data));
                    self.ground_tiles.insert(tile, uploaded);
                }
                Done::Scenery(objects, mut blades, sounds) => {
                    self.place_sounds(tile, &sounds);
                    for blade in &mut blades {
                        renderer.prepare(&blade.model);
                        // The train's track knows how the points are set now.
                        if let Some(train) = &self.train {
                            blade.snap(&train.graph);
                        }
                    }
                    self.blades.insert(tile, blades);
                    self.scenery_tiles.insert(tile, objects);
                    scenery_changed = true;
                }
            }
        }
        if scenery_changed {
            let none = HashMap::new();
            let signals = self.train.as_mut().and_then(|train| train.signals.as_mut());
            self.crowd = Crowd::new(
                self.scenery_tiles.values().flatten(),
                self.clock as f32,
                signals.as_ref().map_or(&none, |signals| signals.objects()),
            );
            if let Some(signals) = signals {
                signals.dress_all(&mut self.crowd);
            }
            self.crowd
                .set_time(self.midnight_offset + self.clock, &self.source.loader);
            for (model, _) in &self.crowd.models {
                renderer.prepare(model);
            }
        }
    }

    /// Asks for the tiles around one, and drops those far away.
    fn choose(&mut self, here: Tile) {
        self.chosen_at = Some(here);
        // A little further than needed, so that going back and forth loads nothing.
        let reach = self.distance / f64::from(TILE_SIZE);
        let near = |tile: Tile, spare: f64| is_within(tile, here, reach + spare);
        self.ground_tiles.retain(|&tile, _| near(tile, 2.0));
        self.scenery_tiles.retain(|&tile, _| near(tile, 2.0));
        self.blades.retain(|&tile, _| near(tile, 2.0));
        if let Some(drive) = self.train.as_mut().and_then(|train| train.drive.as_mut()) {
            drive.keep_sound_tiles(|tile| near(tile, 2.0));
        }
        self.source.forget(|tile| near(tile, 3.0));

        let steps = reach.ceil() as i32 + 1;
        let mut wanted: Vec<Job> = (-steps..=steps)
            .flat_map(|x| (-steps..=steps).map(move |z| [here[0] + x, here[1] + z]))
            .filter(|&tile| near(tile, 1.0))
            .flat_map(|tile| {
                let ground = !self.ground_tiles.contains_key(&tile);
                let scenery = !self.scenery_tiles.contains_key(&tile);
                let ground = ground.then_some(Job::Ground(tile));
                ground
                    .into_iter()
                    .chain(scenery.then_some(Job::Scenery(tile)))
            })
            .collect();
        wanted.sort_by_key(|&job| match job {
            // Ground comes sooner, as if it were nearer, because it is seen first.
            Job::Ground(tile) => distance_squared(tile, here) / 4,
            Job::Scenery(tile) => distance_squared(tile, here),
        });
        self.workers.want(wanted.into_iter());
    }

    /// Gives the driven train's sound those of a scenery tile.
    fn place_sounds(&mut self, tile: Tile, sounds: &[SceneSound]) {
        let clock = self.clock as f32;
        let Some(train) = &mut self.train else { return };
        let signals = train.signals.as_ref();
        let Some(drive) = &mut train.drive else {
            return;
        };
        let sounds = sounds
            .iter()
            // What signalling runs was placed with its script's names.
            .filter(|found| !signals.is_some_and(|s| s.is_crossing(found.sound.object)))
            .map(|found| {
                let mut cycle = found.cycle.clone();
                if let Some(cycle) = &mut cycle {
                    // As far on as what is drawn.
                    cycle.time = (cycle.time + clock) % cycle.length;
                }
                (&found.sound, cycle)
            });
        drive.place_sounds(&self.library, Some(tile), sounds);
    }

    /// Whether a tile can be seen from anywhere on `here`, with `spare` tiles more.
    fn is_near(&self, tile: Tile, here: Tile, spare: f64) -> bool {
        is_within(tile, here, self.distance / f64::from(TILE_SIZE) + spare)
    }

    pub fn draw(
        &mut self,
        renderer: &mut Renderer,
        target: &wgpu::TextureView,
        size: (u32, u32),
        camera: &Camera,
        time: f64,
    ) {
        if let Some(train) = &mut self.train {
            train.update_text_models(renderer);
            if let Some((car, false)) = self.inside {
                train.load_interior(car, renderer);
            }
        }
        for (model, _) in &self.crowd.models {
            renderer.prepare(model);
        }
        renderer.set_environment(self.surroundings.environment());
        let tiles: Vec<_> = self.ground_tiles.values().flatten().collect();
        let crowd_poses = self.crowd.poses();
        let mut batches: Vec<_> = self
            .crowd
            .models
            .iter()
            .zip(&crowd_poses)
            .map(|((model, placements), poses)| Batch {
                model,
                placements,
                poses,
            })
            .collect();
        let (train_places, train_poses) = self
            .train
            .as_ref()
            .map(|train| train.placements(self.inside))
            .unwrap_or_default();
        let cab_place: Vec<_> = self
            .train
            .as_ref()
            .filter(|_| matches!(self.inside, Some((_, true))))
            .and_then(Train::driver_placement)
            .into_iter()
            .collect();
        let passenger = self
            .train
            .as_ref()
            .zip(self.inside)
            .and_then(|(train, at)| {
                let model = train.interior(at).filter(|_| !at.1)?;
                Some((model, train.cars.get(at.0)?.place?))
            });
        let passenger_place: Vec<_> = passenger.iter().map(|&(_, place)| place).collect();
        let coupler_places = self
            .train
            .as_ref()
            .map(Train::coupler_places)
            .unwrap_or_default();
        let coupler_poses: Vec<Vec<Option<&NodePose>>> = coupler_places
            .iter()
            .map(|places| vec![None; places.len()])
            .collect();
        let cab_poses = [self
            .train
            .as_ref()
            .and_then(|train| train.cab_pose.as_ref())];
        if let Some(train) = &self.train {
            for ((model, placements), poses) in
                train.models.iter().zip(&train_places).zip(&train_poses)
            {
                batches.push(Batch {
                    model,
                    placements,
                    poses,
                });
            }
            for ((model, placements), poses) in train
                .couplers
                .models
                .iter()
                .zip(&coupler_places)
                .zip(&coupler_poses)
            {
                batches.push(Batch {
                    model,
                    placements,
                    poses,
                });
            }
            if let Some((model, _)) = &train.cab {
                batches.push(Batch {
                    model,
                    placements: &cab_place,
                    poses: &cab_poses,
                });
            }
            if let Some((model, _)) = passenger {
                batches.push(Batch {
                    model,
                    placements: &passenger_place,
                    poses: &[None],
                });
            }
        }
        let part_places: Vec<Vec<Placement>> = self
            .train
            .iter()
            .flat_map(|train| &train.cab_parts)
            .map(|part| {
                cab_place
                    .iter()
                    .map(|car| Placement {
                        position: car.position
                            + DVec3::from(car.axes * part.matrix.w_axis.truncate()),
                        axes: car.axes * Mat3::from_mat4(part.matrix),
                    })
                    .collect()
            })
            .collect();
        let part_poses: Vec<_> = self
            .train
            .iter()
            .flat_map(|train| &train.cab_parts)
            .map(|part| [Some(&part.pose)])
            .collect();
        let parts = self.train.iter().flat_map(|train| &train.cab_parts);
        for ((part, placements), poses) in parts.zip(&part_places).zip(&part_poses) {
            batches.push(Batch {
                model: &part.model,
                placements,
                poses,
            });
        }
        batches.extend(self.blades.values().flatten().map(|blade| Batch {
            model: &blade.model,
            placements: std::slice::from_ref(&blade.placed),
            poses: &[],
        }));
        let scene = Scene {
            batches: &batches,
            ground: Some((&self.ground, &tiles)),
        };
        renderer.render(target, size, camera, time, &scene);
    }
}

impl Source {
    fn ground(&self, [x, z]: Tile) -> Option<GroundTileData> {
        let around: Vec<_> = (-1..=1)
            .flat_map(|north| (-1..=1).map(move |east| [x + east, z + north]))
            .map(|tile| self.terrain(tile))
            .collect();
        let heights =
            HeightGrid::new(|[east, north]| around[(4 + east + 3 * north) as usize].as_deref())?;
        let mixes = [[0, 0], [1, 0], [0, 1], [1, 1]].map(|[east, north]| {
            cached(&self.mixes, [x + east, z + north], |tile| {
                self.route.ground_mix(tile)
            })
        });
        let cells = GroundCells::new(&self.style, &heights, |[east, north]| {
            mixes[east + 2 * north].as_deref()
        });
        let size = Terrain::SIZE as i32;
        let points = (0..=size)
            .flat_map(|north| (0..=size).map(move |east| (east, north)))
            .map(|(east, north)| GroundPoint {
                height: heights.height(east, north),
                slope: heights
                    .slope(east, north)
                    .map(|rise| rise / Terrain::SPACING),
            })
            .collect();
        let layers = cells.layers.iter().map(|layer| GroundTileLayer {
            texture: layer.texture.into(),
            strengths: layer.strengths,
        });
        Some(GroundTileData {
            points,
            layers: layers.collect(),
            cells: cells.cells,
        })
    }

    fn scenery(&self, tile: Tile) -> (Vec<Object>, Vec<Blade>, Vec<SceneSound>) {
        let placed = self.route.scenery(tile);
        let placed = placed
            .inspect_err(|error| eprintln!("{error}"))
            .unwrap_or_default();
        let trackside = self.trackside.get_or_init(|| self.read_trackside());
        let trackside = trackside.get(&tile).into_iter().flatten();
        let mut objects = Vec::new();
        let mut sounds = Vec::new();
        for entity in placed.iter().chain(trackside) {
            objects.extend(self.loader.object(entity));
            sounds.extend(self.loader.sounds(entity));
        }
        let (track, blades) = self.track(tile);
        objects.extend(track);
        (objects, blades, sounds)
    }

    /// The track, roads and lofts whose curves are in the tile.
    fn track(&self, tile: Tile) -> (Vec<Object>, Vec<Blade>) {
        let (ribbons, graph, motors) = self.ribbons.get_or_init(|| {
            let network = self.route.track();
            let network = network
                .inspect_err(|error| eprintln!("{error}"))
                .unwrap_or_default();
            let graph = TrackGraph::new(&network);
            let motors = network
                .junctions
                .iter()
                .map(|j| (j.manual, j.transition_time))
                .collect();
            let ribbons = network.ribbons.into_iter().map(|r| (r.id, r)).collect();
            (ribbons, graph, motors)
        });
        let junctions = self
            .junctions
            .get_or_init(|| self.find_junctions(ribbons, graph, motors));
        let curves = self.route.track_curves(tile);
        let curves = curves
            .inspect_err(|error| eprintln!("{error}"))
            .unwrap_or_default();
        let roads = self.route.roads(tile).unwrap_or_default();
        let lofts = self.route.lofts(tile).unwrap_or_default();
        let track = curves.iter().filter_map(|(id, curves)| {
            let mut piece = Piece::new(ribbons.get(id)?, curves);
            piece.overlap = junctions.overlaps.get(id);
            Some(piece)
        });
        let others = roads
            .ribbons
            .iter()
            .chain(&lofts.ribbons)
            .map(|ribbon| Piece::new(ribbon, &ribbon.curves));
        track::tile_objects(&self.loader, tile, junctions, graph, track.chain(others))
    }

    /// Where the track of the whole route runs into itself. A junction can cross tiles.
    fn find_junctions(
        &self,
        ribbons: &HashMap<Guid, Ribbon>,
        graph: &TrackGraph,
        motors: &[Motor],
    ) -> Junctions {
        let tiles = self.route.tiles(Layer::Track);
        let tiles = tiles
            .inspect_err(|error| eprintln!("{error}"))
            .unwrap_or_default();
        let mut curves = Vec::new();
        for tile in tiles {
            match self.route.track_curves(tile) {
                Ok(found) => curves.extend(found),
                Err(error) => eprintln!("{error}"),
            }
        }
        // Which line draws what depends on the order, so keep it the same every time.
        curves.sort_by_key(|&(id, _)| id);
        let (ids, lines): (Vec<_>, Vec<_>) = curves
            .iter()
            .filter_map(|(id, curves)| {
                let ribbon = ribbons.get(id)?;
                let kit = ribbon.properties.iter().find_map(|property| {
                    let PropertyKind::Section { blueprint, .. } = &property.kind else {
                        return None;
                    };
                    let section = self.loader.section(blueprint.as_ref()?)?;
                    section.junction.is_some().then_some(section)
                })?;
                let kit = kit.junction.as_ref()?;
                let rules = &kit.properties;
                let line = TrackLine {
                    curves,
                    heights: &ribbon.heights,
                    half: kit.half,
                    rail_width: rules.rail_width,
                    timbers: TimberRules {
                        pitch: rules.sleeper_pitch,
                        max_length: rules.sleeper_max_length,
                        overhang: rules.sleeper_overhang,
                    },
                };
                Some((*id, line))
            })
            .unzip();
        let numbers: HashMap<Guid, usize> = ids.iter().copied().zip(0..).collect();
        let mut points: Vec<_> = graph.points().collect();
        points.sort_by_key(|&(_, (ribbon, end), _)| (ribbon, end == End::Finish));
        let mut rules: HashMap<BlueprintId, Option<TrackRules>> = HashMap::new();
        let (switches, found): (Vec<_>, Vec<_>) = points
            .into_iter()
            .filter_map(|(junction, toe, exits)| {
                // Slips name a way out once for each state that takes it.
                let mut ways: Vec<(Guid, End)> = Vec::new();
                for &exit in exits {
                    if numbers.contains_key(&exit.0) && !ways.contains(&exit) {
                        ways.push(exit);
                    }
                }
                let exits = ways
                    .iter()
                    .map(|&(ribbon, end)| (numbers[&ribbon], end == End::Start))
                    .collect();
                let (manual, own) = motors.get(junction).copied().unwrap_or_default();
                let seconds = if own > 0.0 {
                    own
                } else {
                    let ribbon = ribbons.get(&toe.0).into_iter();
                    let id = ribbon
                        .flat_map(|ribbon| &ribbon.properties)
                        .find_map(|property| match &property.kind {
                            PropertyKind::TrackRule(id) => id.as_ref(),
                            _ => None,
                        });
                    let read = id.and_then(|id| {
                        *rules.entry(id.clone()).or_insert_with(|| {
                            let bytes = self.loader.library().read_blueprint(
                                &id.provider,
                                &id.product,
                                &id.path,
                            )?;
                            TrackRules::read(&bytes.ok()?).ok()
                        })
                    });
                    read.map_or(0.0, |rules| {
                        if manual {
                            rules.manual_seconds
                        } else {
                            rules.automatic_seconds
                        }
                    })
                };
                (ways.len() > 1).then_some((Switch { exits }, (Points { toe, seconds }, ways)))
            })
            .unzip();
        let overlaps = ids
            .into_iter()
            .zip(world::overlaps(&lines, &switches))
            .filter(|(_, overlap)| !overlap.ranges.is_empty())
            .collect();
        Junctions {
            overlaps,
            switches: found,
        }
    }

    /// Signals, signs, junction parts and so on are in the track network.
    fn read_trackside(&self) -> HashMap<Tile, Vec<Entity>> {
        let network = self.route.track();
        let network = network
            .inspect_err(|error| eprintln!("{error}"))
            .unwrap_or_default();
        let items = network
            .ribbons
            .into_iter()
            .flat_map(|ribbon| ribbon.properties)
            .filter_map(|property| match property.kind {
                PropertyKind::Item { entity, .. } => Some(entity),
                _ => None,
            });
        let junctions = network.junctions.into_iter().flat_map(|j| j.entities);
        let mut tiles = HashMap::<_, Vec<_>>::new();
        for entity in without_copies(items.chain(junctions)) {
            if let Some(placement) = entity.placement {
                let tile = placement.position.tile;
                tiles.entry(tile).or_default().push(entity);
            }
        }
        tiles
    }

    fn terrain(&self, tile: Tile) -> Option<Arc<Terrain>> {
        cached(&self.terrain, tile, |tile| self.route.terrain(tile))
    }

    fn forget(&self, keep: impl Fn(Tile) -> bool) {
        lock(&self.terrain).retain(|&tile, _| keep(tile));
        lock(&self.mixes).retain(|&tile, _| keep(tile));
        self.loader.forget_unused();
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    // Nothing is left half done in what these protect.
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Two threads may load the same tile at once, which is wasteful but does no harm.
fn cached<T>(
    cache: &Cache<T>,
    tile: Tile,
    load: impl FnOnce(Tile) -> std::result::Result<Option<T>, Error>,
) -> Option<Arc<T>> {
    if let Some(known) = lock(cache).get(&tile) {
        return known.clone();
    }
    let loaded = load(tile)
        .inspect_err(|error| eprintln!("{error}"))
        .ok()
        .flatten()
        .map(Arc::new);
    lock(cache).insert(tile, loaded.clone());
    loaded
}

/// The route's terrain blueprint, or the game's plain one if the route's is not installed.
fn ground_style(library: &Library, id: Option<&BlueprintId>) -> Result<GroundStyle> {
    let own = id.and_then(|id| {
        let found = library.read_blueprint(&id.provider, &id.product, &id.path);
        if found.is_none() {
            eprintln!("not installed: {}/{}/{}", id.provider, id.product, id.path);
        }
        found
    });
    let default = || {
        library.read_blueprint(
            "Kuju",
            "RailSimulatorCore",
            r"Environment\Terrain\Default.xml",
        )
    };
    match own.or_else(default) {
        Some(bytes) => Ok(
            GroundStyle::read(&bytes?).map_err(|error| format!("terrain blueprint: {error}"))?
        ),
        None => Ok(GroundStyle::default()),
    }
}

fn ground_pictures(library: &Library, style: &GroundStyle) -> Vec<GroundPictures> {
    let load = |name: &str| {
        read_texture(library, name)
            .inspect_err(|error| eprintln!("texture {name}: {error}"))
            .ok()
    };
    style
        .textures
        .iter()
        .map(|texture| {
            if texture.wang {
                ('A'..='H')
                    .map(|letter| load(&format!("{}_{letter}", texture.name)))
                    .collect()
            } else {
                vec![load(&texture.name)]
            }
        })
        .collect()
}

fn read_texture(library: &Library, name: &str) -> Result<Texture> {
    let path = library.find_texture("", name).ok_or("not found")?;
    Ok(assets::read_texture(&assets::read_file(path)?)?)
}

fn tile_at(position: DVec3) -> Tile {
    [position.x, position.z].map(|metres| (metres / f64::from(TILE_SIZE)).floor() as i32)
}

fn distance_squared(a: Tile, b: Tile) -> i64 {
    let axis = |i: usize| i64::from(a[i] - b[i]).pow(2);
    axis(0) + axis(1)
}

fn is_within(tile: Tile, here: Tile, tiles: f64) -> bool {
    distance_squared(tile, here) as f64 <= tiles * tiles
}

#[cfg(test)]
mod limit_tests {
    use world::{Guid, Property, PropertyKind, TrackFollower};

    use super::*;

    #[test]
    fn freight_gets_the_secondary_limit() {
        let ribbon = Guid([1, 2]);
        let properties: Properties = HashMap::from([(
            ribbon,
            vec![Property {
                from: 0.0,
                to: 100.0,
                kind: PropertyKind::SpeedLimit {
                    primary: 60,
                    secondary: 45,
                },
            }],
        )]);
        let rules = Rules::new();
        let place = TrackFollower {
            ribbon,
            at: 50.0,
            forward: true,
        };
        assert_eq!(limit_at(&properties, &rules, &place, false), Some(60));
        assert_eq!(limit_at(&properties, &rules, &place, true), Some(45));
        // With no secondary value the primary one holds.
        assert_eq!(pick(60, 0, true), 60);
    }
}

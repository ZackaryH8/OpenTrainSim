//! Shows a route, loading what is near the camera.

use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use assets::{Library, Texture};
use glam::{DVec3, Mat3, Quat, Vec3};
use render::{
    Batch, Camera, GpuModel, Ground, GroundPictures, GroundPoint, GroundTile, GroundTileData,
    GroundTileLayer, NodePose, PickMesh, Placement, Renderer, Scene,
};
use world::{
    BlueprintId, BogieBlueprint, Curve, Direction, Entity, Error, GroundCells, GroundMix,
    GroundStyle, Guid, HeightGrid, HeightPoint, Layer, Property, PropertyKind, Ribbon, Route,
    SpawnPoint, TILE_SIZE, Terrain, TrackFollower, TrackGraph, VehicleBlueprint,
};

use crate::animate;
use crate::args::Args;
use crate::audio::Under;
use crate::chase::{self, ChaseCamera};
use crate::coupler::{self, Couplers};
use crate::drive::{Drive, Vehicle};
use crate::fleet;
use crate::hud;
use crate::loader::{Result, open_model};
use crate::place;
use crate::scenery::{Crowd, Loader, Object, without_copies};
use crate::track::{self, Piece};
use crate::track_sound::TrackSounds;
use crate::work::Workers;

type Tile = [i32; 2];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Job {
    Ground(Tile),
    Scenery(Tile),
}

enum Done {
    Ground(Option<GroundTileData>),
    Scenery(Vec<Object>),
}

/// A scenario that can start a train.
pub struct ScenarioInfo {
    pub folder: std::path::PathBuf,
    pub name: String,
    /// Seconds since midnight.
    pub start_time: f32,
    pub spawns: Vec<SpawnPoint>,
}

pub struct RouteView {
    ground: Ground,
    ground_tiles: HashMap<Tile, Option<GroundTile>>,
    scenery_tiles: HashMap<Tile, Vec<Object>>,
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
    /// The camera is in the driver's seat.
    in_cab: bool,
    /// The time of day when `clock` read 0, seconds since midnight.
    midnight_offset: f64,
    /// The route shows kilometres.
    metric: bool,
    library: Arc<Library>,
}

/// The shape of each ribbon that has curves.
type Shapes = HashMap<Guid, (Vec<Curve>, Vec<HeightPoint>)>;

/// One vehicle of a train.
struct TrainCar {
    /// Index into `Train::models`; `None` if the pack has no model for it.
    model: Option<usize>,
    /// Faces the back of the train.
    flipped: bool,
    /// Metres from the front of the train to the middle of this vehicle.
    behind: f32,
    /// Metres.
    length: f32,
    /// Where its nodes are once animations have moved them. `None` until they do.
    pose: Option<NodePose>,
    /// Its couplers.
    ends: coupler::Ends,
    gear: RunningGear,
    /// Where it stands, from the last time the train was put on the track.
    place: Option<Placement>,
}

/// What a vehicle's blueprints say about how it stands on the track.
#[derive(Default)]
struct RunningGear {
    /// Front first. Empty if the vehicle has none that can be placed.
    bogies: Vec<place::Bogie>,
    /// The collision box: metres up to its middle, across and along.
    collision: [f32; 3],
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
                let file = library.find_blueprint(&id.provider, &id.product, &id.path)?;
                let read = BogieBlueprint::read(&fs::read(&file).ok()?)
                    .inspect_err(|error| eprintln!("{}: {error}", file.display()))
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
        }
    }
}

/// Models running along the track, one behind the other.
struct Train {
    models: Vec<GpuModel>,
    /// The coupler models of the cars.
    couplers: Couplers,
    cars: Vec<TrainCar>,
    /// The car the camera follows.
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
    /// Which track sounds are where, for the driven train.
    track_sounds: TrackSounds,
    /// Physics and levers, when the train is driven.
    drive: Option<Drive>,
    /// The driven car's cab seen from inside, and its surfaces for the mouse to hit.
    cab: Option<(GpuModel, PickMesh)>,
    cab_pose: Option<NodePose>,
    /// The camera outside the train.
    camera: ChaseCamera,
}

type Properties = HashMap<Guid, Vec<Property>>;

/// The track as the train needs it.
fn read_track(
    route: &Route,
    library: &Arc<Library>,
) -> Result<(TrackGraph, Shapes, Properties, TrackSounds)> {
    let network = route.track()?;
    let graph = TrackGraph::new(&network);
    let sounds = TrackSounds::new(library, &network);
    let mut curves = HashMap::new();
    for tile in route.tiles(Layer::Track)? {
        curves.extend(route.track_curves(tile)?);
    }
    let shapes = network
        .ribbons
        .iter()
        .filter_map(|ribbon| {
            let curves = curves.remove(&ribbon.id)?;
            Some((ribbon.id, (curves, ribbon.heights.clone())))
        })
        .collect();
    let properties = network
        .ribbons
        .into_iter()
        .map(|ribbon| (ribbon.id, ribbon.properties))
        .collect();
    Ok((graph, shapes, properties, sounds))
}

impl Train {
    /// One model on the route's first stretch of track (`--train`).
    fn new(
        args: &Args,
        path: &Path,
        route: &Route,
        library: &Arc<Library>,
        renderer: &mut Renderer,
    ) -> Result<Self> {
        let (model, _) = open_model(path, &args.hidden, renderer)?;
        let (graph, shapes, properties, track_sounds) = read_track(route, library)?;
        let (ribbon, _) = start_ribbon(route)?;
        let drive = args
            .loco
            .as_deref()
            .map(|loco| Drive::open(library, loco, args.throttle))
            .transpose()?;
        let mut train = Self {
            models: vec![model],
            couplers: Couplers::default(),
            cars: vec![TrainCar {
                model: Some(0),
                flipped: false,
                behind: 0.0,
                length: 20.0,
                pose: None,
                ends: [None, None],
                gear: RunningGear::default(),
                place: None,
            }],
            driver: 0,
            graph,
            shapes,
            properties,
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
            drive,
            camera: ChaseCamera::default(),
        };
        train.place_cars();
        Ok(train)
    }

    /// A train standing at a spawn point, ready to drive.
    fn spawn(
        route: &Route,
        library: &Arc<Library>,
        renderer: &mut Renderer,
        train: &fleet::Train,
        spawn: &SpawnPoint,
        throttle: f32,
    ) -> Result<Self> {
        let (graph, shapes, properties, track_sounds) = read_track(route, library)?;
        let mut models: Vec<GpuModel> = Vec::new();
        let mut loaded: HashMap<&Path, usize> = HashMap::new();
        let mut cars = Vec::new();
        let mut couplers = Couplers::default();
        let mut behind = 0.0;
        for vehicle in &train.vehicles {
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
                pose: None,
                ends: couplers.ends(library, &vehicle.blueprint, renderer),
                gear: RunningGear::read(library, &vehicle.blueprint),
                place: None,
            });
            behind += vehicle.length;
        }
        let mut follower = TrackFollower {
            ribbon: spawn.ribbon,
            at: spawn.at,
            forward: spawn.direction != Direction::Backwards,
        };
        // The offset names the end of the train that stands on the spawn point.
        if spawn.offset.contains("Rear") {
            follower.advance(&graph, behind);
        }
        let vehicles: Vec<_> = train
            .vehicles
            .iter()
            .map(|vehicle| Vehicle {
                blueprint: vehicle.blueprint.clone(),
                flipped: vehicle.flipped,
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
            track_sounds,
            trail: vec![follower.ribbon],
            follower,
            speed: 0.0,
            cab: load_cab(Some(&drive), renderer),
            cab_pose: None,
            drive: Some(drive),
            camera: ChaseCamera::default(),
        };
        train.place_cars();
        Ok(train)
    }

    fn advance(&mut self, seconds: f64) {
        self.advance_front(seconds);
        if self.trail.last() != Some(&self.follower.ribbon) {
            self.trail.push(self.follower.ribbon);
            if self.trail.len() > 64 {
                self.trail.remove(0);
            }
        }
        self.move_nodes();
        self.place_cars();
    }

    fn advance_front(&mut self, seconds: f64) {
        let slope = self.slope();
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
        if let Some(drive) = &mut self.drive {
            drive.set_track(under);
            for (index, position, axes) in positions {
                drive.set_place(index, position, axes);
            }
            let moved = drive.advance(seconds, slope);
            if self.follower.advance(&self.graph, moved as f32) > 0.0 {
                // The buffers.
                drive.halt();
            }
            return;
        }
        let left = self
            .follower
            .advance(&self.graph, (self.speed * seconds) as f32);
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
            if vehicle == self.driver
                && let Some((cab, _)) = &self.cab
            {
                let pose = self.cab_pose.get_or_insert_with(|| cab.rest_pose());
                animate::apply_cab(cab, pose, &update);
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

    /// What the HUD shows of the line: the train, and what is ahead the way it goes.
    fn line(&self) -> hud::Track {
        let Some(drive) = &self.drive else {
            return hud::Track::default();
        };
        let reading_speed = drive.gauges().speed;
        let backwards = reading_speed < -0.1;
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
        // ASSUMPTION(Q61): the limit is the lowest anywhere under the train, so that a higher
        // one counts once the rear is past it.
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
        let marks = marks_ahead(
            &self.graph,
            &self.properties,
            lead,
            self.limit_at(&lead),
            reach,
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
        limit_at(&self.properties, place)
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
    fn stand(&self, car: &TrainCar) -> Option<(Placement, Vec<f32>)> {
        let ahead = if car.flipped { -1.0 } else { 1.0 };
        let bogies: Option<Vec<_>> = car
            .gear
            .bogies
            .iter()
            .map(|bogie| {
                let frame = place::bogie(bogie, |offset| {
                    let behind = car.behind - ahead * (bogie.pivot + offset);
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
            return Some((body, yaws.collect()));
        }
        let (position, forward) = self.on_track(car.behind, car.flipped)?;
        let axes = Mat3::from_cols(Vec3::new(forward.z, 0.0, -forward.x), Vec3::Y, forward);
        Some((Placement { position, axes }, Vec::new()))
    }

    /// Works out where every car stands, and turns the bogies of their models. A car that
    /// cannot be placed stays where it was.
    fn place_cars(&mut self) {
        let stands: Vec<_> = self.cars.iter().map(|car| self.stand(car)).collect();
        for (car, stand) in self.cars.iter_mut().zip(stands) {
            let Some((place, yaws)) = stand else { continue };
            car.place = Some(place);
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

    /// The camera outside the train, `seconds` on. `ground` gives the terrain height.
    fn chase(
        &mut self,
        seconds: f32,
        keys: chase::Keys,
        ground: impl Fn(DVec3) -> Option<f64>,
    ) -> Option<Camera> {
        let vehicle = |car: &TrainCar| {
            let [centre, width, length] = car.gear.collision;
            Some(chase::Vehicle {
                place: car.place?,
                centre,
                width,
                length,
            })
        };
        // A car that cannot be placed stands in for itself with no box, so that the others
        // keep their numbers.
        let driver = vehicle(self.cars.get(self.driver)?)?;
        let vehicles: Vec<_> = self
            .cars
            .iter()
            .map(|car| {
                vehicle(car).unwrap_or(chase::Vehicle {
                    length: 0.0,
                    ..driver
                })
            })
            .collect();
        self.camera.update(
            seconds,
            keys,
            &vehicles,
            self.driver,
            ground,
            crate::args::FOV,
        )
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

    /// Where each model stands, in the order of `models`. Looking from inside the cab, the
    /// driven car's outside is left out.
    fn placements(&self, in_cab: bool) -> (Vec<Vec<Placement>>, Vec<Vec<Option<&NodePose>>>) {
        let mut places = vec![Vec::new(); self.models.len()];
        let mut poses = vec![Vec::new(); self.models.len()];
        let hidden = (in_cab && self.cab.is_some()).then_some(self.driver);
        for (index, car) in self.cars.iter().enumerate() {
            if hidden == Some(index) {
                continue;
            }
            if let (Some(model), Some(place)) = (car.model, car.place) {
                places[model].push(place);
                poses[model].push(car.pose.as_ref());
            }
        }
        (places, poses)
    }
}

/// Metres between the places looked at along the line.
const SAMPLE: f32 = 10.0;

/// The speed limit on the track at `place`, in the route's unit.
fn limit_at(properties: &Properties, place: &TrackFollower) -> Option<i32> {
    properties
        .get(&place.ribbon)?
        .iter()
        .find_map(|property| match property.kind {
            PropertyKind::SpeedLimit { primary, .. }
                if primary > 0 && property.from <= place.at && place.at <= property.to =>
            {
                Some(primary)
            }
            _ => None,
        })
}

/// The signals and changes of speed limit within `reach` metres ahead of `from`, taking the
/// points as they are set.
fn marks_ahead(
    graph: &TrackGraph,
    properties: &Properties,
    from: TrackFollower,
    mut limit: Option<i32>,
    reach: f32,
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
            // ASSUMPTION(Q62): a signal is shown once, where its first link is, whichever way
            // it faces.
            for property in properties.get(&ribbon).into_iter().flatten() {
                let PropertyKind::Item { class, link, .. } = &property.kind else {
                    continue;
                };
                let passed = if forward {
                    a < property.from && property.from <= b
                } else {
                    b <= property.from && property.from < a
                };
                if class == "Signal" && *link == Some(0) && passed {
                    marks.push((covered + (property.from - a).abs(), hud::Mark::Signal));
                }
            }
            covered += (b - a).abs();
        }
        travelled += SAMPLE;
        let here = limit_at(properties, &place);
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
    ribbons: OnceLock<HashMap<Guid, Ribbon>>,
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
        let metric = route.properties.origin.is_some_and(|at| !uses_miles(at));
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
            terrain: Mutex::default(),
            mixes: Mutex::default(),
        });
        let workers = {
            let source = source.clone();
            Workers::new(move |job| match job {
                Job::Ground(tile) => Done::Ground(source.ground(tile)),
                Job::Scenery(tile) => Done::Scenery(source.scenery(tile)),
            })
        };
        Ok(Self {
            ground: Ground::new(renderer, &pictures),
            ground_tiles: HashMap::new(),
            scenery_tiles: HashMap::new(),
            crowd: Crowd::default(),
            clock: 0.0,
            workers,
            source,
            distance,
            chosen_at: None,
            train,
            in_cab: false,
            midnight_offset: 12.0 * 3600.0,
            metric,
            library,
        })
    }

    /// The scenarios that have somewhere to start a train, by name.
    pub fn scenarios(&self) -> Vec<ScenarioInfo> {
        let folders = self.source.route.scenarios().unwrap_or_default();
        let mut found: Vec<_> = folders
            .iter()
            .filter_map(|folder| {
                let scenario = world::Scenario::open(folder).ok()?;
                let spawns = scenario.network.spawn_points;
                (!spawns.is_empty()).then(|| ScenarioInfo {
                    folder: folder.clone(),
                    name: scenario.properties.name.any().to_owned(),
                    start_time: scenario.properties.start_time,
                    spawns,
                })
            })
            .collect();
        found.sort_by(|a, b| a.name.cmp(&b.name));
        found
    }

    pub fn library(&self) -> &Library {
        &self.library
    }

    /// The game's folder, which holds `Assets`.
    pub fn game_folder(&self) -> &Path {
        self.library.root().parent().unwrap_or(Path::new(""))
    }

    /// Sets the time of day to `seconds` since midnight.
    pub fn set_time(&mut self, seconds: f32) {
        self.midnight_offset = f64::from(seconds) - self.clock;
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
        self.train = Some(Train::spawn(
            &self.source.route,
            &self.library,
            renderer,
            train,
            spawn,
            throttle,
        )?);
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

    /// The height of the ground.
    pub fn height(&self, position: DVec3) -> Option<f64> {
        self.source.height(position)
    }

    /// Whether the camera is in the driver's seat, so that the cab is drawn from inside.
    pub fn set_in_cab(&mut self, in_cab: bool) {
        self.in_cab = in_cab;
    }

    pub fn advance(&mut self, seconds: f64) {
        self.clock += seconds;
        self.crowd.advance(seconds as f32);
        if let Some(train) = &mut self.train {
            train.advance(seconds);
        }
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

    /// The camera that follows the train, `seconds` on.
    pub fn chase(&mut self, seconds: f64, keys: chase::Keys) -> Option<Camera> {
        let source = &self.source;
        let ground = |at| source.height(at);
        self.train.as_mut()?.chase(seconds as f32, keys, ground)
    }

    /// The camera outside the train, for the mouse and the keys that act once.
    pub fn chase_camera(&mut self) -> Option<(&mut ChaseCamera, usize)> {
        let train = self.train.as_mut()?;
        Some((&mut train.camera, train.cars.len()))
    }

    /// The view from the driver's seat. `head` turns it: right and up, radians, within what
    /// the cab allows.
    pub fn cab(&self, head: [f32; 2]) -> Option<Camera> {
        let train = self.train.as_ref()?;
        let cab = train.drive.as_ref()?.cab()?;
        let placement = train.driver_placement()?;
        let [x, y, z] = cab.offset;
        let position = placement.position + (placement.axes * Vec3::new(x, y, z)).as_dvec3();
        // The cab looks along its own Z, which the vehicle's axes carry onto the map.
        let [dx, dy, dz] = cab.direction;
        let look = (placement.axes * Vec3::new(dx, dy, dz)).as_dvec3();
        let turn = |angle: f32, limit: f32| angle.clamp(-limit, limit);
        Some(Camera {
            position,
            yaw: look.x.atan2(look.z) as f32 + turn(head[0], cab.turn[0]),
            pitch: (look.y / look.length()).asin() as f32 + turn(head[1], cab.turn[1]),
            fov: cab.fov[1].max(crate::args::FOV),
        })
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

    /// How far the driver can turn their head: sideways and up or down, radians.
    pub fn cab_turn(&self) -> Option<[f32; 2]> {
        Some(self.train.as_ref()?.drive.as_ref()?.cab()?.turn)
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
                Done::Scenery(objects) => {
                    self.scenery_tiles.insert(tile, objects);
                    scenery_changed = true;
                }
            }
        }
        if scenery_changed {
            self.crowd = Crowd::new(self.scenery_tiles.values().flatten(), self.clock as f32);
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

    /// Whether a tile can be seen from anywhere on `here`, with `spare` tiles more.
    fn is_near(&self, tile: Tile, here: Tile, spare: f64) -> bool {
        is_within(tile, here, self.distance / f64::from(TILE_SIZE) + spare)
    }

    pub fn draw(
        &self,
        renderer: &mut Renderer,
        target: &wgpu::TextureView,
        size: (u32, u32),
        camera: &Camera,
        time: f64,
    ) {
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
            .map(|train| train.placements(self.in_cab))
            .unwrap_or_default();
        let cab_place: Vec<_> = self
            .train
            .as_ref()
            .filter(|_| self.in_cab)
            .and_then(Train::driver_placement)
            .into_iter()
            .collect();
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
        }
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

    fn scenery(&self, tile: Tile) -> Vec<Object> {
        let placed = self.route.scenery(tile);
        let placed = placed
            .inspect_err(|error| eprintln!("{error}"))
            .unwrap_or_default();
        let trackside = self.trackside.get_or_init(|| self.read_trackside());
        let trackside = trackside.get(&tile).into_iter().flatten();
        let mut objects: Vec<_> = placed
            .iter()
            .chain(trackside)
            .filter_map(|entity| self.loader.object(entity))
            .collect();
        objects.extend(self.track(tile));
        objects
    }

    /// The track, roads and lofts whose curves are in the tile.
    fn track(&self, tile: Tile) -> Vec<Object> {
        let ribbons = self.ribbons.get_or_init(|| {
            let network = self.route.track();
            let network = network
                .inspect_err(|error| eprintln!("{error}"))
                .unwrap_or_default();
            network.ribbons.into_iter().map(|r| (r.id, r)).collect()
        });
        let curves = self.route.track_curves(tile);
        let curves = curves
            .inspect_err(|error| eprintln!("{error}"))
            .unwrap_or_default();
        let roads = self.route.roads(tile).unwrap_or_default();
        let lofts = self.route.lofts(tile).unwrap_or_default();
        let track = curves
            .iter()
            .filter_map(|(id, curves)| Some(Piece::new(ribbons.get(id)?, curves)));
        let others = roads
            .ribbons
            .iter()
            .chain(&lofts.ribbons)
            .map(|ribbon| Piece::new(ribbon, &ribbon.curves));
        track::tile_object(&self.loader, tile, track.chain(others))
            .into_iter()
            .collect()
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
        let found = library.find_blueprint(&id.provider, &id.product, &id.path);
        if found.is_none() {
            eprintln!("not installed: {}/{}/{}", id.provider, id.product, id.path);
        }
        found
    });
    let default = || {
        library.find_blueprint(
            "Kuju",
            "RailSimulatorCore",
            r"Environment\Terrain\Default.xml",
        )
    };
    match own.or_else(default) {
        Some(path) => Ok(GroundStyle::read(&fs::read(&path)?)
            .map_err(|error| format!("{}: {error}", path.display()))?),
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
    Ok(assets::read_texture(&fs::read(path)?)?)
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

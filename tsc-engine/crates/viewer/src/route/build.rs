//! Puts a train on the track: its cars, text models, and starting speed.

use super::traffic::Traffic;
use super::*;

mod portals;
mod texts;

impl Train {
    /// One model on the route's first stretch of track (`--train`).
    pub(super) fn new(
        args: &Args,
        path: &Path,
        route: &Route,
        library: &Arc<Library>,
        renderer: &mut Renderer,
    ) -> Result<Self> {
        let (model, source) = open_model(path, &args.hidden, renderer)?;
        let mut garage = Garage::new(renderer.uploader());
        let model = garage.keep(path, Lettered::new(model, source));
        let (graph, shapes, properties, rules, track_sounds, signals, chart) =
            read_track(route, library, Default::default())?;
        let (ribbon, _) = start_ribbon(route)?;
        let drive = args
            .loco
            .as_deref()
            .map(|loco| Drive::open(library, loco, args.throttle))
            .transpose()?;
        let (root_digits, text_models) = args
            .loco
            .as_deref()
            .and_then(|loco| assets::read_file(loco).ok())
            .map(|bytes| text_geometry(library, &bytes, false))
            .unwrap_or_default();
        let kit = Kit::new(library.clone(), renderer.uploader().clone());
        let follower = TrackFollower {
            ribbon,
            at: 0.0,
            forward: true,
        };
        let mut train = Self {
            garage,
            couplers: Couplers::default(),
            stock: Stock {
                number: 0,
                service: String::new(),
                class: 0,
                order: None,
                ends: [follower; 2],
                awake: true,
                trail: vec![ribbon],
                follower,
                cars: vec![TrainCar {
                    engine: true,
                    model: Some(model),
                    lettered: None,
                    flipped: false,
                    behind: 0.0,
                    length: 20.0,
                    origin: 0.0,
                    closed: [0.0; 2],
                    pose: None,
                    ends: [None, None],
                    text_models,
                    root_digits,
                    root_text: None,
                    seated: Seated::default(),
                    gear: RunningGear::default(),
                    frames: Vec::new(),
                    slopes: Vec::new(),
                    place: None,
                    held: None,
                    ride: Default::default(),
                    between: None,
                    views: args
                        .loco
                        .as_deref()
                        .map(|loco| read_views(library, loco))
                        .unwrap_or_default(),
                    lamps: args
                        .loco
                        .as_deref()
                        .and_then(|loco| assets::read_file(loco).ok())
                        .map(|bytes| kit.lights(&bytes))
                        .unwrap_or_default(),
                }],
            },
            others: Vec::new(),
            last_number: 0,
            taken: false,
            shunting: Shunting::default(),
            driver: 0,
            signs: signs_beside(&properties, &rules, &shapes),
            graph,
            shapes,
            properties,
            rules,
            origin: Default::default(),
            clock: 0.0,
            metric: None,
            zoom: Cell::default(),
            secondary: false,
            line: None,
            track_sounds,
            speed: args.speed,
            cab: load_cab(drive.as_ref(), renderer),
            cab_pose: None,
            windows: Windscreens::default(),
            cab_parts: args
                .loco
                .as_deref()
                .and_then(|loco| assets::read_file(loco).ok())
                .map(|bytes| load_cab_parts(library, &bytes, renderer))
                .unwrap_or_default(),
            drive,
            interiors: HashMap::new(),
            signals: None,
            chart,
            whereabouts: Rc::default(),
            guide: Default::default(),
            traffic: Default::default(),
        };
        train.place_cars();
        train.start_signals(signals, library);
        Ok(train)
    }

    /// A train standing on the route, ready to drive.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn standing(
        route: &Route,
        library: &Arc<Library>,
        renderer: &mut Renderer,
        train: &fleet::Train,
        stand: Stand<'_>,
        others: &[Placed],
        changes: TrackChanges<'_>,
        throttle: f32,
        opening: Opening,
    ) -> Result<Self> {
        let (graph, shapes, properties, rules, track_sounds, signals, chart) =
            read_track(route, library, changes)?;
        let mut builder = Builder {
            library,
            kit: Kit::new(library.clone(), renderer.uploader().clone()),
            garage: Garage::new(renderer.uploader()),
            now: true,
            renderer,
            couplers: Couplers::default(),
            known: HashMap::new(),
        };
        let cars = builder.cars(&train.vehicles);
        // The other trains are read when the camera comes to them.
        builder.now = false;
        // The front of the train, and the ribbons it stands on, back to front.
        let behind = cars.last().map_or(0.0, |car| car.behind + car.length / 2.0);
        let (follower, trail) = match stand {
            Stand::Spawn(spawn) => {
                let mut follower = TrackFollower {
                    ribbon: spawn.ribbon,
                    at: spawn.at,
                    forward: spawn.direction != Direction::Backwards,
                };
                if graph.length(spawn.ribbon).is_none() {
                    let start = &spawn.name;
                    return Err(format!("the route no longer has the track {start} is on").into());
                }
                // The offset names the part of the train that stands on the spawn point.
                if !follower.stand_train(&graph, spawn.front_ahead(behind), behind) {
                    return Err("the train does not fit on the track at the spawn point".into());
                }
                let trail = graph.way_behind(follower, spawn.ribbon, behind + 100.0);
                (follower, trail)
            }
            Stand::Placed(consist) => {
                placed(&graph, consist, behind).ok_or("the train is not on the track")?
            }
        };
        let vehicles = driven_as(train);
        let mut drive =
            Drive::open_consist_at(library, &vehicles, train.driver, throttle, opening)?;
        let in_portal = |of: &&Placed| !of.consist.portal.is_empty();
        let portal_trains: Vec<_> = others.iter().filter(in_portal).collect();
        let others = builder.others(others, &graph, &mut drive);
        let waiting = builder.in_portals(portal_trains, others.len());
        let Builder {
            garage, couplers, ..
        } = builder;
        let mut train = Self {
            garage,
            couplers,
            stock: Stock {
                number: 0,
                service: String::new(),
                class: match stand {
                    Stand::Placed(consist) => class_of(consist),
                    Stand::Spawn(_) => 0,
                },
                order: None,
                cars,
                ends: [follower; 2],
                follower,
                trail,
                awake: true,
            },
            last_number: others.len() + waiting.len(),
            taken: false,
            others,
            shunting: Shunting::default(),
            driver: train.driver,
            signs: signs_beside(&properties, &rules, &shapes),
            graph,
            shapes,
            properties,
            rules,
            origin: Default::default(),
            clock: 0.0,
            metric: None,
            zoom: Cell::default(),
            secondary: false,
            line: None,
            track_sounds,
            speed: 0.0,
            cab: load_cab(Some(&drive), renderer),
            cab_pose: None,
            windows: Windscreens::default(),
            cab_parts: train
                .vehicles
                .get(train.driver)
                .and_then(|vehicle| assets::read_file(&vehicle.blueprint).ok())
                .map(|bytes| load_cab_parts(library, &bytes, renderer))
                .unwrap_or_default(),
            drive: Some(drive),
            interiors: HashMap::new(),
            signals: None,
            chart,
            whereabouts: Rc::default(),
            guide: Default::default(),
            traffic: Traffic {
                waiting,
                ..Default::default()
            },
        };
        train.place_cars();
        for other in 0..train.others.len() {
            train.settle(other);
        }
        // A train the player puts on a spawn point takes the place of what stood there.
        if matches!(stand, Stand::Spawn(_)) {
            for other in (0..train.others.len()).rev() {
                if train.stock.overlaps(&train.others[other], train.rails()) {
                    train.others.remove(other);
                    if let Some(drive) = &mut train.drive {
                        drive.remove_train(other);
                    }
                }
            }
        }
        train.start_signals(signals, library);
        Ok(train)
    }

    /// Metres and metres per second, as the signals are told of the train.
    pub(super) fn size_and_speed(&self) -> (f32, f32) {
        match &self.drive {
            Some(drive) => (drive.length(), drive.gauges().speed as f32),
            None => (
                self.stock.cars.iter().map(|car| car.length).sum(),
                self.speed as f32,
            ),
        }
    }
}

/// A train the scenario has on the route.
pub(super) struct Placed {
    /// Which of the other trains in its file it is. `None` for one made in the game.
    pub order: Option<usize>,
    pub consist: Consist,
    pub train: fleet::Train,
}

/// Where a scenario has a train of this length: its front, and the ribbons under it.
fn placed(
    graph: &TrackGraph,
    consist: &Consist,
    length: f32,
) -> Option<(TrackFollower, Vec<Guid>)> {
    let front = consist.front.as_ref()?;
    let follower = TrackFollower {
        ribbon: front.ribbon,
        at: front.at,
        forward: front.direction != Direction::Backwards,
    };
    graph.length(front.ribbon)?;
    let rear = consist
        .rear
        .as_ref()
        .map_or(front.ribbon, |rear| rear.ribbon);
    // Some room past the train's length, as the rear may be just over a node.
    let trail = graph.way_behind(follower, rear, length + 100.0);
    Some((follower, trail))
}

fn driven_as(train: &fleet::Train) -> Vec<Vehicle> {
    let vehicles = train.vehicles.iter().map(|vehicle| Vehicle {
        blueprint: vehicle.blueprint.clone(),
        flipped: vehicle.flipped,
        number: vehicle.number.clone(),
        cargo: vehicle.cargo.clone(),
        disabled: vehicle.disabled,
    });
    vehicles.collect()
}

/// Loads the vehicles of trains, each kind and model once.
struct Builder<'a> {
    library: &'a Arc<Library>,
    renderer: &'a mut Renderer,
    kit: Kit,
    garage: Garage,
    /// The models go on the GPU at once, not when the camera comes near.
    now: bool,
    couplers: Couplers,
    /// A car of each blueprint, facing forwards.
    known: HashMap<std::path::PathBuf, TrainCar>,
}

impl Builder<'_> {
    /// The cars of a train, one behind the other.
    fn cars(&mut self, vehicles: &[fleet::Placed]) -> Vec<TrainCar> {
        let mut behind = 0.0;
        let cars = vehicles.iter().map(|vehicle| {
            let mut car = match self.known.get(&vehicle.blueprint) {
                Some(car) => car.clone(),
                None => {
                    let car = self.car(vehicle);
                    self.known.insert(vehicle.blueprint.clone(), car.clone());
                    car
                }
            };
            let middle = behind + vehicle.length / 2.0;
            let origin = middle
                + if vehicle.flipped {
                    -vehicle.origin
                } else {
                    vehicle.origin
                };
            car.flipped = vehicle.flipped;
            (car.behind, car.origin) = (middle, origin);
            car.closed = [middle, origin];
            behind += vehicle.length;
            car
        });
        cars.collect()
    }

    fn car(&mut self, vehicle: &fleet::Placed) -> TrainCar {
        let library = self.library;
        let bytes = assets::read_file(&vehicle.blueprint).ok();
        let (root_digits, mut text_models) = bytes
            .as_deref()
            .map(|bytes| {
                let seated = VehicleBlueprint::read(bytes)
                    .is_ok_and(|car| library.find_model(&car.passenger_interior).is_some());
                text_geometry(library, bytes, seated)
            })
            .unwrap_or_default();
        for child in &mut text_models {
            if !child.plain {
                self.garage.expect(&child.path, &child.digits);
            }
            // Posed before the first update, which carries what the scripts showed and hid.
            child.model = self.garage.open(&child.path, self.now, self.renderer);
            let nodes = child.model.as_ref().and_then(|model| model.nodes());
            child.pose = nodes.map(|nodes| nodes.rest_pose());
        }
        let model = vehicle.model.as_ref();
        if let Some(path) = model {
            self.garage.expect(path, &root_digits);
        }
        let model = model.and_then(|path| self.garage.open(path, self.now, self.renderer));
        TrainCar {
            engine: vehicle.engine,
            model,
            lettered: None,
            flipped: false,
            behind: 0.0,
            length: vehicle.length,
            origin: 0.0,
            closed: [0.0; 2],
            pose: None,
            ends: self
                .couplers
                .ends(library, &vehicle.blueprint, self.renderer),
            text_models,
            root_digits,
            root_text: None,
            seated: Seated::default(),
            gear: RunningGear::read(library, &vehicle.blueprint),
            frames: Vec::new(),
            slopes: Vec::new(),
            place: None,
            held: None,
            ride: Default::default(),
            between: None,
            views: read_views(library, &vehicle.blueprint),
            lamps: bytes
                .as_deref()
                .map(|bytes| self.kit.lights(bytes))
                .unwrap_or_default(),
        }
    }

    /// The scenario's other trains, given to the drive too. Those not on the track are left out.
    fn others(&mut self, trains: &[Placed], graph: &TrackGraph, drive: &mut Drive) -> Vec<Stock> {
        let trains = trains.iter().filter(|of| of.consist.portal.is_empty());
        let trains: Vec<_> = trains.collect();
        let vehicles: Vec<_> = trains.iter().map(|of| driven_as(&of.train)).collect();
        let on_track: Vec<_> = trains
            .into_iter()
            .zip(vehicles)
            .filter_map(|(of, vehicles)| {
                let Placed { consist, train, .. } = of;
                let length = train.vehicles.iter().map(|vehicle| vehicle.length).sum();
                let place = placed(graph, consist, length);
                if place.is_none() {
                    eprintln!("a train is left out: it is not on the track");
                }
                let service = consist.driver.as_ref().map(|driver| driver.service.any());
                let service = (service.unwrap_or_default(), class_of(consist), of.order);
                let manned = consist.driver.is_some();
                Some((train, vehicles, (place?, service, manned)))
            })
            .collect();
        let (vehicles, places): (Vec<_>, Vec<_>) = on_track
            .into_iter()
            .map(|(train, vehicles, place)| (vehicles, (train, place)))
            .unzip();
        let there = drive.add_trains(&vehicles);
        let opened = places.into_iter().zip(there).filter(|(_, there)| *there);
        let opened: Vec<_> = opened.collect();
        for (index, ((_, (.., manned)), _)) in opened.iter().enumerate() {
            drive.set_manned(index, *manned);
        }
        let opened = opened.into_iter();
        let stocks = opened.zip(1..).map(
            |(((train, (place, (service, class, order), _)), _), number)| Stock {
                number,
                service: service.to_owned(),
                class,
                order,
                cars: self.cars(&train.vehicles),
                ends: [place.0; 2],
                follower: place.0,
                trail: place.1,
                awake: false,
            },
        );
        stocks.collect()
    }
}

/// The `ServiceClass` of a train's driver, 0 if it has none.
fn class_of(consist: &Consist) -> i32 {
    let driver = consist.driver.as_ref();
    driver.map_or(0, |driver| driver.service_class)
}

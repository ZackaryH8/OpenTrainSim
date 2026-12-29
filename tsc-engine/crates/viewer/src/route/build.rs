//! Puts a train on the track: its cars, text models, and starting speed.

use super::traffic::Traffic;
use super::*;

mod portals;

impl Train {
    /// Applies script text to the vehicles' own number materials and named text children, of the
    /// driven train and of those by `eye`, and the `second` of the day on the cab's clocks.
    pub(super) fn update_text_models(&mut self, renderer: &mut Renderer, eye: DVec3, second: u32) {
        /// Letters further off than this cannot be read, metres.
        const LEGIBLE: f64 = 400.0;
        let Some(drive) = &self.drive else { return };
        let others = self.others.iter_mut().enumerate();
        let near = others.filter(|(_, other)| other.awake && other.is_near(eye, LEGIBLE));
        let near = near.map(|(index, other)| (Some(index), other));
        for (train, stock) in std::iter::once((None, &mut self.stock)).chain(near) {
            for (vehicle, car) in stock.cars.iter_mut().enumerate() {
                car.write(&drive.texts(train, vehicle), &mut self.models, renderer);
            }
        }
        let texts = drive.texts(None, self.driver);
        for part in &mut self.cab_parts {
            let wanted = if let Some(seconds) = part.clock {
                let [primary, secondary] = crate::scenery::clock_texts(second);
                [Some(primary), seconds.then_some(secondary)]
            } else {
                [0, 1].map(|set| {
                    texts.iter().find_map(|((name, at), text)| {
                        (*at == set && name.eq_ignore_ascii_case(&part.name)).then(|| text.clone())
                    })
                })
            };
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
            match crate::loader::open_text_model(&part.path, &written, renderer) {
                Ok(model) => {
                    part.pose = model.take_pose(&part.model, part.pose.clone());
                    part.model = model;
                }
                Err(error) => eprintln!("{} text: {error}", part.name),
            }
            part.texts = wanted;
        }
        self.place_cars();
    }

    /// One model on the route's first stretch of track (`--train`).
    pub(super) fn new(
        args: &Args,
        path: &Path,
        route: &Route,
        library: &Arc<Library>,
        renderer: &mut Renderer,
    ) -> Result<Self> {
        let (model, _) = open_model(path, &args.hidden, renderer)?;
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
        let kit = lamps::Kit::new(library.clone(), renderer.uploader().clone());
        let follower = TrackFollower {
            ribbon,
            at: 0.0,
            forward: true,
        };
        let mut train = Self {
            models: vec![model],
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
                    model: Some(0),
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
                    model_path: Some(path.to_owned()),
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
                        .map(|bytes| kit.in_blueprint(&bytes))
                        .unwrap_or_default(),
                }],
            },
            others: Vec::new(),
            last_number: 0,
            taken: false,
            shunting: Shunting::default(),
            driver: 0,
            signs: signs_beside(&properties, &rules, &shapes, route_metric(route)),
            graph,
            shapes,
            properties,
            rules,
            origin: Default::default(),
            clock: 0.0,
            metric: route_metric(route),
            secondary: false,
            line: None,
            track_sounds,
            speed: args.speed,
            cab: load_cab(drive.as_ref(), renderer),
            cab_pose: None,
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
        points: PointsSaved<'_>,
        throttle: f32,
        opening: Opening,
    ) -> Result<Self> {
        let (graph, shapes, properties, rules, track_sounds, signals, chart) =
            read_track(route, library, points)?;
        let mut builder = Builder {
            library,
            kit: lamps::Kit::new(library.clone(), renderer.uploader().clone()),
            renderer,
            models: Vec::new(),
            loaded: HashMap::new(),
            plain: HashMap::new(),
            couplers: Couplers::default(),
            known: HashMap::new(),
        };
        let cars = builder.cars(&train.vehicles);
        // The front of the train, and the ribbons it stands on, back to front.
        let behind = cars.last().map_or(0.0, |car| car.behind + car.length / 2.0);
        let (follower, trail) = match stand {
            Stand::Spawn(spawn) => {
                let mut follower = TrackFollower {
                    ribbon: spawn.ribbon,
                    at: spawn.at,
                    forward: spawn.direction != Direction::Backwards,
                };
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
            models, couplers, ..
        } = builder;
        let mut train = Self {
            models,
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
            signs: signs_beside(&properties, &rules, &shapes, route_metric(route)),
            graph,
            shapes,
            properties,
            rules,
            origin: Default::default(),
            clock: 0.0,
            metric: route_metric(route),
            secondary: false,
            line: None,
            track_sounds,
            speed: 0.0,
            cab: load_cab(Some(&drive), renderer),
            cab_pose: None,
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

impl TrainCar {
    /// Applies the text its scripts gave it.
    fn write(
        &mut self,
        texts: &HashMap<(String, i32), String>,
        models: &mut Vec<GpuModel>,
        renderer: &mut Renderer,
    ) {
        let car = self;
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
                    // Scripts report a change once, so what they hid must stay hidden.
                    let old = car.model.and_then(|index| models.get(index));
                    car.pose = old
                        .zip(car.pose.take())
                        .map(|(old, pose)| model.take_pose(old, pose));
                    car.model = Some(models.len());
                    models.push(model);
                    car.root_text = Some(text.clone());
                }
                Err(error) => eprintln!("vehicle text: {error}"),
            }
        }
        for text_model in &mut car.text_models {
            // The lights and the like were loaded with the train.
            if text_model.plain {
                continue;
            }
            let text = texts.get(&(text_model.name.clone(), 0)).or_else(|| {
                texts.iter().find_map(|((name, set), text)| {
                    (*set == 0 && name.eq_ignore_ascii_case(&text_model.name)).then_some(text)
                })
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
                    let index = models.len();
                    models.push(model);
                    text_model.model = Some(index);
                    text_model.text = Some(text.clone());
                }
                Err(error) => {
                    eprintln!("{} text: {error}", text_model.name)
                }
            }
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
    kit: lamps::Kit,
    models: Vec<GpuModel>,
    loaded: HashMap<std::path::PathBuf, Option<usize>>,
    plain: HashMap<std::path::PathBuf, Option<usize>>,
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
        for child in text_models.iter_mut().filter(|child| child.plain) {
            // Before the first update, which carries what the scripts showed and hid.
            let index = match self.plain.get(&child.path) {
                Some(&index) => index,
                None => {
                    let model = crate::loader::open_text_model(&child.path, &[], self.renderer);
                    let index = model
                        .inspect_err(|error| eprintln!("{}: {error}", child.name))
                        .ok()
                        .map(|model| {
                            self.models.push(model);
                            self.models.len() - 1
                        });
                    self.plain.insert(child.path.clone(), index);
                    index
                }
            };
            if let Some(index) = index {
                child.pose = Some(self.models[index].rest_pose());
                child.model = Some(index);
            }
        }
        let model = vehicle.model.as_ref().and_then(|path| {
            if let Some(&index) = self.loaded.get(path) {
                return index;
            }
            let index = open_model(path, &[], self.renderer)
                .inspect_err(|error| eprintln!("{error}"))
                .ok()
                .map(|(model, _)| {
                    self.models.push(model);
                    self.models.len() - 1
                });
            self.loaded.insert(path.clone(), index);
            index
        });
        TrainCar {
            engine: vehicle.engine,
            model,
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
            model_path: vehicle.model.clone(),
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
                .map(|bytes| self.kit.in_blueprint(bytes))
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
                Some((train, vehicles, (place?, service)))
            })
            .collect();
        let (vehicles, places): (Vec<_>, Vec<_>) = on_track
            .into_iter()
            .map(|(train, vehicles, place)| (vehicles, (train, place)))
            .unzip();
        let there = drive.add_trains(&vehicles);
        let opened = places.into_iter().zip(there).filter(|(_, there)| *there);
        let stocks = opened.zip(1..).map(
            |(((train, (place, (service, class, order))), _), number)| Stock {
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

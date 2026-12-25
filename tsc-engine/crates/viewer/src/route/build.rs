//! Puts a train on the track: its cars, text models, and starting speed.

use super::*;

impl Train {
    /// Applies script text to the train's own number materials and named text children.
    pub(super) fn update_text_models(&mut self, renderer: &mut Renderer) {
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
                // The lights and the like were loaded with the train.
                if text_model.plain {
                    continue;
                }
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
    pub(super) fn new(
        args: &Args,
        path: &Path,
        route: &Route,
        library: &Arc<Library>,
        renderer: &mut Renderer,
    ) -> Result<Self> {
        let (model, _) = open_model(path, &args.hidden, renderer)?;
        let (graph, shapes, properties, rules, track_sounds, signals, chart) =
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
            .and_then(|loco| assets::read_file(loco).ok())
            .map(|bytes| text_geometry(library, &bytes))
            .unwrap_or_default();
        let kit = lamps::Kit::new(library.clone(), renderer.uploader().clone());
        let mut train = Self {
            models: vec![model],
            couplers: Couplers::default(),
            cars: vec![TrainCar {
                engine: true,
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
                lamps: args
                    .loco
                    .as_deref()
                    .and_then(|loco| assets::read_file(loco).ok())
                    .map(|bytes| kit.in_blueprint(&bytes))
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
                .and_then(|loco| assets::read_file(loco).ok())
                .map(|bytes| load_cab_parts(library, &bytes, renderer))
                .unwrap_or_default(),
            drive,
            interiors: HashMap::new(),
            signals: None,
            chart,
        };
        train.place_cars();
        train.start_signals(signals, library);
        Ok(train)
    }

    /// A train standing on the route, ready to drive.
    pub(super) fn standing(
        route: &Route,
        library: &Arc<Library>,
        renderer: &mut Renderer,
        train: &fleet::Train,
        stand: Stand<'_>,
        saves: &[JunctionSave],
        throttle: f32,
    ) -> Result<Self> {
        let (graph, shapes, properties, rules, track_sounds, signals, chart) =
            read_track(route, library, saves)?;
        let mut models: Vec<GpuModel> = Vec::new();
        let mut loaded: HashMap<&Path, usize> = HashMap::new();
        let mut plain: HashMap<std::path::PathBuf, usize> = HashMap::new();
        let mut cars = Vec::new();
        let kit = lamps::Kit::new(library.clone(), renderer.uploader().clone());
        let mut couplers = Couplers::default();
        let mut behind = 0.0;
        for vehicle in &train.vehicles {
            let blueprint_bytes = assets::read_file(&vehicle.blueprint).ok();
            let (root_digits, text_models) = blueprint_bytes
                .as_deref()
                .map(|bytes| text_geometry(library, bytes))
                .unwrap_or_default();
            let mut text_models = text_models;
            for child in text_models.iter_mut().filter(|child| child.plain) {
                // Before the first update, which carries what the scripts showed and hid.
                let index = match plain.get(&child.path) {
                    Some(&index) => Some(index),
                    None => match crate::loader::open_text_model(&child.path, &[], renderer) {
                        Ok(model) => {
                            models.push(model);
                            plain.insert(child.path.clone(), models.len() - 1);
                            Some(models.len() - 1)
                        }
                        Err(error) => {
                            eprintln!("{}: {error}", child.name);
                            None
                        }
                    },
                };
                if let Some(index) = index {
                    child.pose = Some(models[index].rest_pose());
                    child.model = Some(index);
                }
            }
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
                engine: vehicle.engine,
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
                lamps: blueprint_bytes
                    .as_deref()
                    .map(|bytes| kit.in_blueprint(bytes))
                    .unwrap_or_default(),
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
                // The offset names the part of the train that stands on the spawn point.
                follower.advance(&graph, spawn.front_ahead(behind));
                let trail = graph.way_behind(follower, spawn.ribbon, behind + 100.0);
                (follower, trail)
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
                .and_then(|vehicle| assets::read_file(&vehicle.blueprint).ok())
                .map(|bytes| load_cab_parts(library, &bytes, renderer))
                .unwrap_or_default(),
            drive: Some(drive),
            interiors: HashMap::new(),
            signals: None,
            chart,
        };
        train.place_cars();
        train.start_signals(signals, library);
        Ok(train)
    }

    /// Metres and metres per second, as the signals are told of the train.
    pub(super) fn size_and_speed(&self) -> (f32, f32) {
        match &self.drive {
            Some(drive) => (drive.length(), drive.gauges().speed as f32),
            None => (
                self.cars.iter().map(|car| car.length).sum(),
                self.speed as f32,
            ),
        }
    }
}

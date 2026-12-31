//! Saving a drive and going on from it later (spec: `save-load.md`).
//!
//! The trains come first in the file: they have to be made and their scripts loaded before the
//! rest can be put back.

use dispatcher::{Progress, State};
use saves::Archive;
use world::{Entity, Follower, Vehicle, VehicleKind};

use super::*;
use crate::popup::Popup;
use crate::saved;

/// What has to be known before anything else can be put back.
#[derive(Debug, Default, PartialEq)]
struct Head {
    /// Seconds since the scenario started, and since midnight.
    since: f64,
    time: f64,
    /// As scenarios name it.
    season: String,
    /// The driver has the tasks the scenario gives.
    tasks: bool,
    /// The states of the points, a digit each.
    points: String,
    /// The driven one first.
    trains: Vec<SavedTrain>,
    /// Which of the scenario's trains are still in their portals.
    waiting: Vec<usize>,
}

#[derive(Debug, Clone, PartialEq)]
struct SavedTrain {
    service: String,
    /// Its driver's `ServiceClass`.
    class: i32,
    /// Which of the scenario's other trains it is.
    order: Option<usize>,
    /// How far the computer has got with driving it.
    progress: Option<Progress>,
    /// Which vehicle is driven.
    driver: usize,
    front: TrackFollower,
    /// The ribbons it stands on, back to front.
    trail: Vec<Guid>,
    vehicles: Vec<SavedVehicle>,
}

#[derive(Debug, Clone, Default, PartialEq)]
struct SavedVehicle {
    blueprint: BlueprintId,
    engine: bool,
    flipped: bool,
    number: String,
    /// An engine out of use.
    disabled: bool,
}

const SEASONS: [&str; 4] = [
    "SEASON_SPRING",
    "SEASON_SUMMER",
    "SEASON_AUTUMN",
    "SEASON_WINTER",
];

const NOWHERE: TrackFollower = TrackFollower {
    ribbon: Guid([0, 0]),
    at: 0.0,
    forward: true,
};

impl Head {
    fn keep(&mut self, archive: &mut Archive) {
        archive.value("since", &mut self.since);
        archive.value("time", &mut self.time);
        archive.value("season", &mut self.season);
        archive.value("tasks", &mut self.tasks);
        archive.value("points", &mut self.points);
        archive.list(
            "trains",
            &mut self.trains,
            SavedTrain::default,
            |a, train| {
                train.keep(a);
            },
        );
        archive.values("waiting", &mut self.waiting);
    }
}

/// Saves how far the computer has got with a train, or puts it back.
fn keep_progress(archive: &mut Archive, progress: &mut Option<Progress>) {
    let (mut state, mut time) = match progress.map(|progress| progress.state) {
        None => (String::new(), 0.0),
        Some(State::Waiting) => ("waiting".to_owned(), 0.0),
        Some(State::Running) => ("running".to_owned(), 0.0),
        Some(State::Standing { until }) => ("standing".to_owned(), until),
        Some(State::Lost { retry }) => ("lost".to_owned(), retry),
        Some(State::Finished | State::Gone) => ("finished".to_owned(), 0.0),
    };
    archive.value("driving", &mut state);
    let state = match state.as_str() {
        "waiting" => State::Waiting,
        "running" => State::Running,
        "standing" => State::Standing { until: 0.0 },
        "lost" => State::Lost { retry: 0.0 },
        "finished" => State::Finished,
        _ => {
            *progress = None;
            return;
        }
    };
    let mut own = progress.unwrap_or(Progress {
        call: 0,
        state,
        front_leads: true,
        speed: 0.0,
    });
    archive.value("until", &mut time);
    archive.value("call", &mut own.call);
    archive.value("front-leads", &mut own.front_leads);
    archive.value("speed", &mut own.speed);
    own.state = match state {
        State::Standing { .. } => State::Standing { until: time },
        State::Lost { .. } => State::Lost { retry: time },
        other => other,
    };
    *progress = Some(own);
}

impl Default for SavedTrain {
    fn default() -> Self {
        Self {
            service: String::new(),
            class: 0,
            order: None,
            progress: None,
            driver: 0,
            front: NOWHERE,
            trail: Vec::new(),
            vehicles: Vec::new(),
        }
    }
}

impl SavedTrain {
    fn keep(&mut self, archive: &mut Archive) {
        archive.value("service", &mut self.service);
        archive.value("class", &mut self.class);
        archive.value("order", &mut self.order);
        keep_progress(archive, &mut self.progress);
        archive.value("driver", &mut self.driver);
        archive.value("ribbon", &mut self.front.ribbon.0);
        archive.value("at", &mut self.front.at);
        archive.value("forward", &mut self.front.forward);
        let mut trail: Vec<_> = self.trail.iter().map(|ribbon| ribbon.0).collect();
        archive.list("trail", &mut trail, Default::default, |archive, ribbon| {
            archive.value("ribbon", ribbon);
        });
        self.trail = trail.into_iter().map(Guid).collect();
        let vehicles = &mut self.vehicles;
        archive.list("vehicles", vehicles, SavedVehicle::default, |a, vehicle| {
            a.value("provider", &mut vehicle.blueprint.provider);
            a.value("product", &mut vehicle.blueprint.product);
            a.value("path", &mut vehicle.blueprint.path);
            a.value("engine", &mut vehicle.engine);
            a.value("flipped", &mut vehicle.flipped);
            a.value("number", &mut vehicle.number);
            a.value("disabled", &mut vehicle.disabled);
        });
    }

    /// As a scenario would have it.
    fn consist(&self) -> Consist {
        let is_driven = |at: usize| at == self.driver;
        let engines = self.vehicles.iter().enumerate();
        let engines = engines.filter(|&(at, own)| own.engine || is_driven(at));
        let driver_engine = engines.map(|(at, _)| at).position(is_driven);
        let vehicles = self.vehicles.iter().enumerate().map(|(at, own)| Vehicle {
            entity: Entity {
                id: Guid::default(),
                name: String::new(),
                blueprint: Some(own.blueprint.clone()),
                reskin: None,
                placement: None,
                child_matrices: Vec::new(),
                saved_light: None,
                planting: None,
                volume: None,
                darkness: None,
                tunnel: None,
                palettes: None,
                water: None,
            },
            kind: match own.engine || is_driven(at) {
                true => VehicleKind::Engine,
                false => VehicleKind::Wagon,
            },
            number: own.number.clone(),
            flipped: own.flipped,
            disabled: own.disabled,
            mass: 0.0,
            speed: 0.0,
            followers: Vec::new(),
            loaded: false,
            cargo: Vec::new(),
        });
        let front = Follower {
            ribbon: self.front.ribbon,
            at: self.front.at,
            direction: match self.front.forward {
                true => Direction::Forwards,
                false => Direction::Backwards,
            },
        };
        Consist {
            vehicles: vehicles.collect(),
            front: Some(front),
            rear: None,
            driver: None,
            direction: Direction::Forwards,
            driver_engine,
            portal: String::new(),
        }
    }
}

/// `Assets/<provider>/<product>/<path>` as a blueprint's name.
fn blueprint_of(file: &Path, assets: &Path) -> Option<BlueprintId> {
    let inside = file.strip_prefix(assets).ok()?;
    let mut parts = inside.iter().map(|part| part.to_string_lossy());
    let (provider, product) = (parts.next()?.into_owned(), parts.next()?.into_owned());
    let path: Vec<_> = parts.collect();
    Some(BlueprintId {
        provider,
        product,
        path: path.join("\\"),
    })
}

impl RouteView {
    /// Whether there is a drive that can be saved: in a scenario that is not over.
    pub fn can_save(&self) -> bool {
        // With the player's train taken by an AI one there is no drive to save.
        let train = self.train.as_ref().filter(|train| !train.taken);
        let drive = train.and_then(|train| train.drive.as_ref());
        self.scenario.is_some() && drive.is_some_and(|drive| !drive.scenario().borrow().is_over())
    }

    /// Saves the drive, in place of an earlier one of the same scenario. `camera` adds where the
    /// player looks from.
    pub fn save(&mut self, camera: &mut Rig) -> Result<()> {
        if !self.can_save() {
            return Err("there is no scenario to save".into());
        }
        let scenario = self.scenario.as_ref().map(|scenario| &scenario.folder);
        let file = scenario.and_then(|folder| saved::file(self.source.route.folder(), folder));
        let file = file.ok_or("there is no folder to save in")?;
        if let Some(drive) = self.drive_mut() {
            drive.before_saving();
        }
        let mut archive = Archive::writer();
        self.head()?.keep(&mut archive);
        self.keep(&mut archive);
        archive.section("camera", |archive| camera.keep(archive));
        saved::write(&file, &archive.into_text())
            .map_err(|error| format!("{}: {error}", file.display()))?;
        println!("saved {}", file.display());
        self.popups.push(Popup {
            paragraphs: vec!["The scenario is saved".to_owned()],
            left: Some(3.0),
            ..Popup::default()
        });
        Ok(())
    }

    /// Goes on with the drive saved of the scenario in `folder`.
    pub fn resume(&mut self, renderer: &mut Renderer, folder: &Path) -> Result<()> {
        let file = saved::file(self.source.route.folder(), folder);
        let file = file.ok_or("there is no folder with saved games")?;
        let text = std::fs::read_to_string(&file);
        let text = text.map_err(|error| format!("{}: {error}", file.display()))?;
        let mut archive = Archive::read(&text)?;
        let mut head = Head::default();
        head.keep(&mut archive);

        self.start_scenario(folder, Some(&head.season), None)?;
        let scenario = self.scenario.as_mut().ok_or("there is no scenario")?;
        let mut trains = head.trains.iter().map(SavedTrain::consist);
        let mut player = trains.next().ok_or("the saved game has no train")?;
        let own = scenario.player.as_ref();
        let tasks = own.filter(|_| head.tasks);
        player.driver = tasks.and_then(|own| own.driver.clone());
        scenario.player = Some(player);
        scenario.rolling = None;
        let waiting: Vec<_> = scenario
            .others
            .iter()
            .filter(|(order, of)| {
                !of.portal.is_empty() && order.is_some_and(|at| head.waiting.contains(&at))
            })
            .cloned()
            .collect();
        let drivers: Vec<_> = scenario.others.drain(..).map(|(_, of)| of.driver).collect();
        let orders = head.trains.iter().skip(1).map(|saved| saved.order);
        let others = trains.zip(orders).map(|(mut consist, order)| {
            consist.driver = order.and_then(|at| drivers.get(at)?.clone());
            (order, consist)
        });
        scenario.others = others.chain(waiting).collect();
        let states = head.points.bytes().map(|state| state.wrapping_sub(b'0'));
        scenario.states = states.collect();
        self.midnight_offset = head.time - self.clock;
        self.drive_placed(renderer, 0.0)?;

        let began = self.clock - head.since;
        if let Some(scenario) = &mut self.scenario {
            scenario.began = began;
        }
        let train = self.train.as_mut().ok_or("the saved game has no train")?;
        let stocks = std::iter::once(&mut train.stock).chain(&mut train.others);
        let stocks: Vec<_> = stocks.collect();
        if stocks.len() != head.trains.len() {
            return Err("a train of the saved game is not on the route any more".into());
        }
        for (stock, saved) in stocks.into_iter().zip(&head.trains) {
            stock.service.clone_from(&saved.service);
            stock.class = saved.class;
            if saved.trail.contains(&saved.front.ribbon) {
                stock.trail.clone_from(&saved.trail);
            }
            if let Some(progress) = saved.progress {
                train.traffic.dispatcher.restore(stock.number, progress);
            }
        }
        // The weather moves on by the time that has passed since it was last looked at.
        self.surroundings
            .update(head.time.rem_euclid(86_400.0) as f32);
        self.keep(&mut archive);
        archive.section("camera", |archive| {
            self.saved_camera = Some(std::mem::replace(archive, Archive::writer()));
        });
        self.tell_train(0.0);
        if let Some(train) = &mut self.train {
            train.place_cars();
            if let Some(signals) = &mut train.signals {
                signals.resume();
            }
            if let Some(drive) = &mut train.drive {
                drive.resume();
            }
        }
        Ok(())
    }

    fn head(&self) -> Result<Head> {
        let (Some(scenario), Some(train)) = (&self.scenario, &self.train) else {
            return Err("there is no scenario to save".into());
        };
        let drive = train.drive.as_ref().ok_or("nobody drives the train")?;
        let assets = self.library.root();
        let describe = |stock: &Stock, which: Option<usize>| {
            let vehicles = drive.stock(which).into_iter().zip(&stock.cars);
            let vehicles = vehicles.map(|((file, flipped, number, disabled), car)| {
                Some(SavedVehicle {
                    blueprint: blueprint_of(&file, assets)?,
                    engine: car.engine,
                    flipped,
                    number,
                    disabled,
                })
            });
            Some(SavedTrain {
                service: stock.service.clone(),
                class: stock.class,
                order: stock.order,
                progress: train.traffic.dispatcher.progress(stock.number),
                driver: if which.is_none() { train.driver } else { 0 },
                front: stock.follower,
                trail: stock.trail.clone(),
                vehicles: vehicles.collect::<Option<_>>()?,
            })
        };
        let others = train.others.iter().enumerate();
        let others = others.map(|(which, stock)| describe(stock, Some(which)));
        let trains = std::iter::once(describe(&train.stock, None)).chain(others);
        let trains: Option<Vec<_>> = trains.collect();
        let states = (0..).map_while(|junction| train.graph.state(junction));
        let season = usize::try_from(self.surroundings.season());
        Ok(Head {
            since: self.clock - scenario.began,
            time: self.midnight_offset + self.clock,
            season: SEASONS[season.unwrap_or_default().min(SEASONS.len() - 1)].to_owned(),
            tasks: self.task.is_some(),
            points: states
                .map(|state| char::from(b'0' + state.min(9)))
                .collect(),
            trains: trains.ok_or("a vehicle is not in the game's Assets folder")?,
            waiting: train
                .traffic
                .waiting
                .iter()
                .filter_map(|waiting| waiting.stock.order)
                .collect(),
        })
    }

    /// Everything but the head and the camera.
    fn keep(&mut self, archive: &mut Archive) {
        self.surroundings.keep(archive);
        if let Some(task) = &mut self.task {
            archive.section("tasks-done", |archive| {
                archive.section("timetable", |archive| task.timetable.keep(archive));
                archive.each("career", &mut task.career, |archive, career| {
                    career.keep(archive);
                });
                archive.value("moved-off", &mut task.moved_off);
            });
        }
        if let Some(drive) = self.drive_mut() {
            archive.section("drive", |archive| drive.keep(archive));
            if archive.is_reading() {
                // What the script said and asked as it started, it had before.
                drive.take_messages();
                drive.take_requests();
            }
        }
        self.popups.keep(archive);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn train() -> SavedTrain {
        let vehicle = |path: &str, engine, flipped| SavedVehicle {
            blueprint: BlueprintId {
                provider: "Made".into(),
                product: "Up".into(),
                path: path.into(),
            },
            engine,
            flipped,
            number: format!("{path} 1"),
            disabled: engine,
        };
        SavedTrain {
            service: "1A01".into(),
            class: 2,
            order: Some(4),
            progress: Some(Progress {
                call: 3,
                state: State::Standing { until: 65.5 },
                front_leads: false,
                speed: 0.0,
            }),
            driver: 2,
            front: TrackFollower {
                ribbon: Guid([u64::MAX, 7]),
                at: 12.25,
                forward: false,
            },
            trail: vec![Guid([1, 2]), Guid([u64::MAX, 7])],
            vehicles: vec![
                vehicle("Engine\\a", true, false),
                vehicle("Wagon\\b", false, false),
                vehicle("Engine\\c", true, true),
            ],
        }
    }

    #[test]
    fn the_head_reads_back_the_same() {
        let mut head = Head {
            since: 61.5,
            time: 43_200.0,
            season: SEASONS[3].into(),
            tasks: true,
            points: "0120".into(),
            trains: vec![train(), SavedTrain::default()],
            waiting: vec![3, 7],
        };
        let mut archive = Archive::writer();
        head.keep(&mut archive);
        let mut read = Head::default();
        read.keep(&mut Archive::read(&archive.into_text()).unwrap());
        assert_eq!(read, head);
    }

    #[test]
    fn a_saved_train_is_driven_from_where_it_was() {
        let consist = train().consist();
        assert_eq!(consist.driven_vehicle(), Some(2));
        let front = consist.front.unwrap();
        assert_eq!((front.at, front.direction), (12.25, Direction::Backwards));
        // Even from something that is no engine.
        let mut odd = train();
        odd.driver = 1;
        assert_eq!(odd.consist().driven_vehicle(), Some(1));
    }

    #[test]
    fn a_blueprint_is_named_by_its_place_in_the_assets() {
        let file = Path::new("/game/Assets/Kuju/Core/RailVehicles/x/y.bin");
        let id = blueprint_of(file, Path::new("/game/Assets")).unwrap();
        assert_eq!(id.provider, "Kuju");
        assert_eq!(id.product, "Core");
        assert_eq!(id.path, "RailVehicles\\x\\y.bin");
        assert_eq!(blueprint_of(file, Path::new("/other")), None);
    }
}

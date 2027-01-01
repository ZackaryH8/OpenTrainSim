//! Starting a scenario on the route, and what it shows over the drive.

use std::collections::HashSet;

use world::TransferPoint;

use super::build::Placed;
use super::running::{Loader, Spot, touches};
use super::*;
use crate::career::Career;
use crate::timetable::{Marker, Setting};

impl RouteView {
    /// The season now, 0 spring to 3 winter.
    pub fn season(&self) -> i32 {
        self.surroundings.season()
    }

    /// Takes the time of day, season, weather and points of the scenario in `folder`.
    pub fn start_scenario(
        &mut self,
        folder: &Path,
        season: Option<&str>,
        weather: Option<&str>,
    ) -> Result<()> {
        let scenario = world::Scenario::open(folder)?;
        let library = self.source.loader.library();
        for pack in &scenario.properties.products {
            library.use_pack(&pack.provider, &pack.product);
        }
        for tile in self.source.add_scenery(&scenario) {
            // Read again with what the scenario has there.
            self.scenery_tiles.remove(&tile);
            self.chosen_at = None;
        }
        let rolling = scenario.rolling.as_ref();
        let rolling = rolling.map(|rolling| &rolling.consist);
        let player = rolling.or(scenario.player()).cloned();
        let is_player = |consist: &Consist| {
            let own = scenario.player();
            own.is_some_and(|own| std::ptr::eq(own, consist))
        };
        // Those that come out of a portal later are not on the track yet.
        let others = scenario
            .consists
            .iter()
            .filter(|consist| !is_player(consist) && !consist.vehicles.is_empty())
            // One in a portal comes out only if somebody drives it.
            .filter(|consist| match consist.portal.is_empty() {
                true => consist.front.is_some(),
                false => consist.driver.is_some(),
            })
            .cloned()
            .enumerate()
            .map(|(order, consist)| (Some(order), consist))
            .collect();
        let places = scenario.places().unwrap_or_else(|error| {
            eprintln!("the scenario's named objects: {error}");
            HashMap::new()
        });
        let mut properties = scenario.properties;
        if let Some(season) = season {
            season.clone_into(&mut properties.season);
        }
        if let Some(path) = weather {
            properties.weather = Some(world::BlueprintId {
                provider: "Kuju".to_owned(),
                product: "RailSimulatorCore".to_owned(),
                path: path.to_owned(),
            });
            properties.weather_extension = None;
        }
        self.midnight_offset = f64::from(properties.start_time) - self.clock;
        self.surroundings.start_scenario(&self.library, &properties);
        // Before anything of the scenario is loaded.
        self.source.loader.set_season(self.surroundings.season());
        let words = Words::open(self.game_folder(), self.source.route.folder(), folder);
        let is_career = properties.class == "eCareerScenarioClass";
        self.scenario = Some(Started {
            name: properties.name.any().to_owned(),
            briefing: words.paragraphs(properties.briefing.any()),
            start: f64::from(properties.start_time),
            career: is_career.then(|| properties.career_rules.unwrap_or_default()),
            free_roam: properties.class == "eFreeRoamScenarioClass",
            folder: folder.to_owned(),
            junctions: scenario.junctions,
            states: Vec::new(),
            player,
            rolling: scenario.rolling,
            others,
            added: scenario.network.added,
            replaced: scenario.network.replaced,
            words: Rc::new(words),
            places,
            began: self.clock,
        });
        Ok(())
    }

    /// The scenario's trains other than the player's. Those with vehicles that are not installed
    /// are left out.
    pub(super) fn other_trains(&self) -> Vec<Placed> {
        let Some(scenario) = &self.scenario else {
            return Vec::new();
        };
        let trains = scenario.others.iter().filter_map(|(order, consist)| {
            let train = fleet::placed(&self.library, consist);
            let train = train.inspect_err(|error| eprintln!("a train is left out: {error}"));
            Some(Placed {
                order: *order,
                consist: consist.clone(),
                train: train.ok()?,
            })
        });
        trains.collect()
    }

    /// Gives the driver of `consist` what they have to do, tells the scenario's script what it can
    /// ask about and starts it.
    pub(super) fn begin(&mut self, consist: Option<&Consist>) {
        self.task = consist.and_then(|consist| self.task_of(consist));
        self.start_traffic();
        let (Some(scenario), Some(train)) = (&mut self.scenario, &mut self.train) else {
            return;
        };
        scenario.began = self.clock;
        train.seat_all(consist, &scenario.others);
        if let Some(driver) = consist.and_then(|consist| consist.driver.as_ref()) {
            driver.service.any().clone_into(&mut train.stock.service);
        }
        let Some(drive) = &mut train.drive else {
            return;
        };
        let state = drive.scenario();
        let mut state = state.borrow_mut();
        state.places = scenario.places.keys().cloned().collect();
        let words = scenario.words.clone();
        state.localise = Some(Box::new(move |key| words.look_up(key)));
        if let Some(task) = &self.task {
            let markers = task.markers.clone();
            let trains = train.whereabouts.clone();
            state.is_there = Some(Box::new(move |service, place| {
                let trains = trains.borrow();
                let mut trains = trains.iter().filter(|(name, _)| name == service);
                let marker = markers.get(place);
                marker.is_some_and(|marker| trains.any(|(_, spans)| touches(spans, marker)))
            }));
        }
        drop(state);
        drive.load_scenario_script(&scenario.folder);
    }

    /// What stands along the track, with what the scenario adds.
    pub(super) fn trackway(&self) -> Option<Trackway> {
        let (train, scenario) = (self.train.as_ref()?, self.scenario.as_ref()?);
        let own = train.properties.iter();
        let own = own.flat_map(|(ribbon, list)| list.iter().map(move |one| (*ribbon, one)));
        let added = scenario.added.iter();
        let added = added.map(|(ribbon, property)| (*ribbon, property));
        let mut places = Trackway::default();
        for (ribbon, property) in own.chain(added) {
            places.add(ribbon, property, &self.library);
        }
        Some(places)
    }

    /// The timetable of the driver of `consist` and where its places are.
    fn task_of(&self, consist: &Consist) -> Option<Task> {
        let driver = consist.driver.as_ref()?;
        let scenario = self.scenario.as_ref()?;
        let places = self.trackway()?;
        let mut instructions = driver.instructions.clone();
        let mut order = Vec::new();
        let mut count = 0;
        for instruction in &mut instructions {
            let active = instruction.active;
            instruction.targets.retain(|target| {
                let known = places.markers.contains_key(&target.entity);
                if !known {
                    eprintln!("the route has no marker {:?}; left out", target.entity);
                }
                order.push((known && active).then_some(count));
                count += usize::from(known && active);
                known
            });
        }
        let setting = Setting {
            career: scenario.career.is_some(),
            destination: driver.destination.clone(),
            markers: places.waits,
        };
        Some(Task {
            timetable: Timetable::new(&instructions, setting),
            order,
            markers: Rc::new(places.markers),
            stands: places
                .stands
                .into_iter()
                .map(|(name, (_, at))| (name, at))
                .collect(),
            stopping: places.stopping,
            boards: places.boards,
            loaders: places.loaders,
            career: scenario.career.map(Career::new),
            vehicles: driver
                .destination
                .as_ref()
                .map_or_else(Vec::new, |target| target.vehicles.clone()),
            moved_off: false,
            platforms: places.platforms,
            picked: None,
        })
    }

    /// The key that closes a message. False if there was none.
    pub fn close_message(&mut self) -> bool {
        let closed = self.popups.close();
        self.closed(closed)
    }

    /// Closes the message whose button `at`, pixels from the top left, is on.
    pub fn click_message(&mut self, at: [f32; 2]) -> bool {
        let closed = self.popups.click(at);
        self.closed(closed)
    }

    /// Tells the script of the message closed, if one was.
    fn closed(&mut self, event: Option<Option<String>>) -> bool {
        let Some(event) = event else {
            return false;
        };
        if let Some(event) = event
            && let Some(drive) = self.drive_mut()
        {
            drive.raise_event(&event);
        }
        true
    }

    /// The next stop, or the one picked in the task list, and the message shown. The stop is
    /// `beside` pixels from the left edge.
    pub fn draw_scenario(
        &mut self,
        overlay: &mut Overlay,
        renderer: &Renderer,
        size: (u32, u32),
        hud: bool,
        beside: f32,
    ) {
        let scale = Ui::hud_scale(size.1);
        if hud
            && let Some(task) = &self.task
            && let Some(train) = &self.train
        {
            let doors = train.drive.as_ref().and_then(Drive::door_key);
            let scenario = self.scenario.as_ref();
            let (start, began) = scenario.map_or((0.0, 0.0), |of| (of.start, of.began));
            let marked = task.marked();
            let objective = marked.and_then(|at| task.timetable.objective_at(at, doors));
            if let Some(objective) = objective {
                let distance = marked
                    .and_then(|at| task.timetable.target(at))
                    .and_then(|(_, target)| train.way_left(task, target))
                    .map(|metres| {
                        if metres <= 0.0 {
                            "Here".to_owned()
                        } else {
                            dash::distance(metres, train.metric.unwrap_or_default())
                        }
                    });
                Popups::draw_next(
                    overlay,
                    scale,
                    beside,
                    &Next {
                        score: task
                            .career
                            .as_ref()
                            .map(|career| career.report(self.clock - began)),
                        action: objective.action,
                        place: objective.place,
                        doing: objective.doing,
                        distance,
                        due: objective
                            .due
                            .map(|due| (start + f64::from(due)).rem_euclid(86_400.0) as u32),
                        // Once there, when it came is no news.
                        eta: self
                            .goal()
                            .filter(|goal| goal.metres.is_none_or(|left| left > 0.0))
                            .and_then(|goal| goal.eta),
                    },
                );
            }
        }
        self.popups.draw(overlay, renderer, size, scale);
    }
}

/// What a scenario's tasks need to know of what stands along the track.
#[derive(Default)]
pub(super) struct Trackway {
    pub markers: Markers,
    /// Where each marker stands by its own saved place, and the ribbon it was read from. Not of
    /// transfer points, which stand where they are on the track.
    stands: HashMap<String, (Guid, DVec3)>,
    pub waits: HashMap<String, Marker>,
    /// The markers at which trains leave the route.
    pub portals: HashSet<String>,
    platforms: Vec<Platform>,
    stopping: HashMap<String, Vec<Spot>>,
    boards: Vec<Spot>,
    loaders: Vec<Loader>,
    /// What each kind of transfer point does.
    kinds: HashMap<BlueprintId, Option<TransferPoint>>,
}

impl Trackway {
    fn add(&mut self, ribbon: Guid, property: &Property, library: &Library) {
        let PropertyKind::Item {
            class,
            label,
            entity,
            wait_time,
            forward,
            ..
        } = &property.kind
        else {
            return;
        };
        let (from, to) = (
            property.from.min(property.to),
            property.from.max(property.to),
        );
        let spot = Spot {
            ribbon,
            at: property.from,
            forward: *forward,
        };
        match class.as_str() {
            "WhistleSign" => self.boards.push(spot),
            "TransferPoint" => {
                if let Some(id) = &entity.blueprint {
                    let read = || {
                        let bytes = library.read_blueprint(&id.provider, &id.product, &id.path)?;
                        TransferPoint::read(&bytes.ok()?)
                    };
                    let kind = self.kinds.entry(id.clone()).or_insert_with(read);
                    self.loaders
                        .extend(kind.map(|point| Loader { spot, point }));
                }
            }
            _ => {}
        }
        let Some(label) = label else { return };
        let stretches = self.markers.entry(label.clone()).or_default();
        stretches.push((ribbon, from, to));
        if let Some(place) = entity.placement.filter(|_| class != "TransferPoint") {
            let [x, z] = place.position.metres();
            let at = (ribbon, DVec3::new(x, place.height.into(), z));
            // Of several with one name always the same.
            let kept = self.stands.entry(label.clone()).or_insert(at);
            if ribbon < kept.0 {
                *kept = at;
            }
        }
        if class == "Portal" {
            self.portals.insert(label.clone());
        }
        if class == "StoppingPoint" {
            self.stopping.entry(label.clone()).or_default().push(spot);
        }
        let kind = marker_kind(entity);
        // Between several stretches of one marker, the longest wait counts.
        let marker = self.waits.entry(label.clone()).or_default();
        marker.wait = marker.wait.max(*wait_time);
        if class == "TrackMarker" && kind.is_none() {
            marker.plain_length = Some(to - from);
        }
        if kind == Some(hud::MarkerKind::Platform) {
            self.platforms.push(Platform { ribbon, from, to });
        }
    }
}

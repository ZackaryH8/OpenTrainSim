//! Running a scenario on the route: its tasks, messages and doors.

use super::*;
use crate::marshalling;

impl RouteView {
    /// Takes the time of day, season, weather and points of the scenario in `folder`.
    pub fn start_scenario(
        &mut self,
        folder: &Path,
        season: Option<&str>,
        weather: Option<&str>,
    ) -> Result<()> {
        let scenario = world::Scenario::open(folder)?;
        let player = scenario.player().cloned();
        let is_player = |consist: &Consist| {
            let own = scenario.player();
            own.is_some_and(|own| std::ptr::eq(own, consist))
        };
        // Those that come out of a portal later are not on the track yet.
        let others = scenario
            .consists
            .iter()
            .filter(|consist| !is_player(consist) && consist.portal.is_empty())
            .filter(|consist| consist.front.is_some() && !consist.vehicles.is_empty())
            .cloned()
            .collect();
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
        let words = Words::open(self.source.route.folder(), folder);
        self.scenario = Some(Started {
            name: properties.name.any().to_owned(),
            briefing: words.paragraphs(properties.briefing.any()),
            start: f64::from(properties.start_time),
            career: properties.class == "eCareerScenarioClass",
            free_roam: properties.class == "eFreeRoamScenarioClass",
            folder: folder.to_owned(),
            junctions: scenario.junctions,
            player,
            others,
            added: scenario.network.added,
            words,
        });
        Ok(())
    }

    /// The scenario's trains other than the player's. Those with vehicles that are not installed
    /// are left out.
    pub(super) fn other_trains(&self) -> Vec<(Consist, fleet::Train)> {
        let Some(scenario) = &self.scenario else {
            return Vec::new();
        };
        let trains = scenario.others.iter().filter_map(|consist| {
            let train = fleet::placed(&self.library, consist);
            let train = train.inspect_err(|error| eprintln!("a train is left out: {error}"));
            Some((consist.clone(), train.ok()?))
        });
        trains.collect()
    }

    /// The timetable of the driver of `consist` and where its places are.
    pub(super) fn task_of(&self, consist: &Consist) -> Option<Task> {
        let driver = consist.driver.as_ref()?;
        let train = self.train.as_ref()?;
        let added = self.scenario.iter().flat_map(|scenario| &scenario.added);
        let properties = train
            .properties
            .iter()
            .flat_map(|(ribbon, list)| list.iter().map(move |property| (ribbon, property)))
            .chain(added.map(|(ribbon, property)| (ribbon, property)));
        let mut markers = Markers::new();
        let mut waits = HashMap::new();
        let mut platforms = Vec::new();
        for (ribbon, property) in properties {
            if let PropertyKind::Item {
                label: Some(label),
                entity,
                wait_time,
                ..
            } = &property.kind
            {
                let (from, to) = (property.from, property.to);
                markers.entry(label.clone()).or_default().push((
                    *ribbon,
                    from.min(to),
                    from.max(to),
                ));
                if *wait_time > 0 {
                    waits.insert(label.clone(), *wait_time);
                }
                let is_platform = entity.blueprint.as_ref().is_some_and(|id| {
                    id.path
                        .to_ascii_lowercase()
                        .ends_with("platform marker.xml")
                });
                if let (true, Some(placement)) = (is_platform, entity.placement) {
                    platforms.push(Platform {
                        ribbon: *ribbon,
                        from: from.min(to),
                        to: from.max(to),
                        at: placement.position.metres(),
                    });
                }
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
            timetable: Timetable::new(&instructions, waits),
            markers,
            platforms,
            picked: None,
        })
    }

    /// Moves the timetable on and takes the messages of the scripts.
    pub(super) fn run_scenario(&mut self, seconds: f64) {
        let Some(scenario) = &self.scenario else {
            return;
        };
        let Some(train) = &mut self.train else {
            return;
        };
        let outcomes = match &mut self.task {
            Some(task) => {
                let spans = train.stock.spans(train.rails());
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
                let shunts = task.timetable.is_shunting();
                let rakes = if shunts { train.rakes() } else { Vec::new() };
                let coupled = |target: &world::Target, done: &[&world::Target]| {
                    marshalling::progress(target, done, &rakes, |rake| {
                        let marker = markers.get(&target.entity);
                        marker.map_or(0, |marker| train.vehicles_on(rake, marker))
                    })
                };
                task.timetable.update(
                    seconds,
                    &Observation {
                        stopped,
                        on: &on,
                        doors_open,
                        coupled: &coupled,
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

    /// The game's door key: opens the doors on the side of the platform the train is at, or shuts
    /// any that are open.
    pub fn toggle_doors(&mut self) {
        let Some(train) = &mut self.train else {
            return;
        };
        let spans = train.stock.spans(train.rails());
        let platforms: Vec<[f64; 2]> = self
            .task
            .iter()
            .flat_map(|task| &task.platforms)
            .filter(|platform| {
                spans.iter().any(|&(r, a, b)| {
                    r == platform.ribbon && a <= platform.to && b >= platform.from
                })
            })
            .map(|platform| platform.at)
            .collect();
        if let Some(drive) = &mut train.drive {
            drive.toggle_doors(&platforms);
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
            let start = self.scenario.as_ref().map_or(0.0, |of| of.start);
            let picked = task.picked.filter(|&at| task.timetable.is_pending(at));
            let objective = picked.map_or_else(
                || task.timetable.objective(doors),
                |at| task.timetable.objective_at(at, doors),
            );
            if let Some(objective) = objective {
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
                    beside,
                    &Next {
                        action: objective.action,
                        place: objective.place,
                        doing: objective.doing,
                        distance,
                        due: objective
                            .due
                            .map(|due| (start + f64::from(due)).rem_euclid(86_400.0) as u32),
                    },
                );
            }
        }
        self.popups.draw(overlay, renderer, size, scale);
    }
}

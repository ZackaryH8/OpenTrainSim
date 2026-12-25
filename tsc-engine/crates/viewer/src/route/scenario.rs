//! Running a scenario on the route: its tasks, messages and doors.

use super::*;

impl RouteView {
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
            career: properties.class == "eCareerScenarioClass",
            free_roam: properties.class == "eFreeRoamScenarioClass",
            folder: folder.to_owned(),
            junctions: scenario.junctions,
            player,
            added: scenario.network.added,
            words: Words::open(self.source.route.folder(), folder),
        });
        Ok(())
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

    /// The game's door key: opens the doors on the side of the platform the train is at, or shuts
    /// any that are open.
    pub fn toggle_doors(&mut self) {
        let Some(train) = &mut self.train else {
            return;
        };
        let spans = train.spans();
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

    /// The next stop and the message shown.
    pub fn draw_scenario(
        &mut self,
        overlay: &mut Overlay,
        renderer: &Renderer,
        size: (u32, u32),
        hud: bool,
    ) {
        let scale = Ui::hud_scale(size.1);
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
}

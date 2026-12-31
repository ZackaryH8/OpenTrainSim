//! A scenario as it runs: the driver's tasks and score, the doors and freight, and the script's
//! messages (spec: `scenarios.md`).

use super::*;
use crate::drive::Around;
use crate::marshalling;
use crate::popup::stays;
use crate::timetable::{Observation, Outcome, Stage};
use script::Recorded;
use world::{InstructionKind, TransferPoint};

/// Metres from a whistle board within which the horn has to sound.
const BOARD_REACH: f32 = 50.0;
/// Metres from a stopping point beyond which the game looks no further.
const STOPPING_REACH: f32 = 1000.0;
/// Seconds a message of the driver's tasks stays.
const MESSAGE: f64 = 8.0;
/// Slower than this, metres per second, a train stands.
const STANDING: f32 = 0.1;

/// Something that stands at one point of the track.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Spot {
    pub ribbon: Guid,
    pub at: f32,
    /// It is for trains going towards the finish of the ribbon.
    pub forward: bool,
}

/// Something that loads and unloads what stands at it.
pub(super) struct Loader {
    pub spot: Spot,
    pub point: TransferPoint,
}

impl RouteView {
    /// Moves the timetable on and takes the messages of the scripts.
    pub(super) fn run_scenario(&mut self, seconds: f64) {
        self.run_tasks(seconds);
        let (Some(scenario), Some(train)) = (&self.scenario, &mut self.train) else {
            return;
        };
        let Some(drive) = &mut train.drive else {
            return;
        };
        for message in drive.take_messages() {
            let mut popup = scenario.words.popup(&message.title, &message.text);
            popup.left = stays(message.seconds);
            popup.pause = message.pause;
            popup.alert = message.kind == MessageKind::Alert;
            popup.event = message.event;
            self.popups.push(popup);
        }
    }

    fn run_tasks(&mut self, seconds: f64) {
        let boarding = (self.is_emptying(), self.platform_time());
        let Some(scenario) = &self.scenario else {
            return;
        };
        let (Some(train), Some(task)) = (&mut self.train, &mut self.task) else {
            return;
        };
        let now = self.clock - scenario.began;
        train.note_whereabouts();
        let around = train.around(&task.boards, self.surroundings.is_dark());
        let outcomes = train.see(now, seconds, task, boarding);
        let Some(drive) = &mut train.drive else {
            return;
        };
        let watched = drive.watch(seconds, &around);
        let state = drive.scenario();
        if state.borrow().is_over() {
            if let Some(career) = &mut task.career {
                career.finish();
            }
            return;
        }
        if let Some(career) = &mut task.career {
            if watched.emergency_button {
                career.emergency_button(now);
            }
            if watched.whistle_ignored {
                career.whistle_ignored(now);
            }
            career.ride(now, &watched.riding);
        }
        let running = task.timetable.current();
        let loading = running.is_some_and(|(instruction, _, stage)| {
            instruction.kind == InstructionKind::PickUpPassengers && stage == Stage::Loading
        });
        // Moving off with the doors open costs a career, once.
        let away = loading && drive.gauges().speed.abs() > f64::from(STANDING).sqrt();
        if away && !std::mem::replace(&mut task.moved_off, away) {
            if task.career.is_some() {
                let text = "The train moved while passengers were getting on and off";
                state.borrow_mut().end(Some(text), "Scenario failed", text);
            } else {
                state.borrow_mut().record_operational_error(1, 1.0);
            }
        }
        task.moved_off = away;
        for outcome in outcomes {
            match outcome {
                Outcome::Event(name) => drive.raise_event(&name),
                Outcome::Message { text, title, keep } => {
                    if keep {
                        let text = Recorded::Text(title.to_owned(), text.any().to_owned());
                        state.borrow_mut().record(text, true);
                        continue;
                    }
                    let mut popup = scenario.words.popup(title, text.any());
                    popup.left = Some(MESSAGE);
                    self.popups.push(popup);
                }
                Outcome::Score(done) => {
                    if let Some(career) = &mut task.career {
                        career.task(now, &done);
                    }
                }
                Outcome::ShutDoors => drive.shut_doors(),
                Outcome::Seated(aboard) => train.stock.seat(aboard, people::AFTER_STOP),
                Outcome::StopTrain => drive.stop_train(),
                Outcome::Ended { success, text } => {
                    let wanted = &task.vehicles;
                    let own = drive.numbers(None);
                    if !wanted.is_empty() && !same_vehicles(wanted, &own) {
                        state.borrow_mut().record_operational_error(10, 1.0);
                    }
                    if drive.gauges().speed.abs() > f64::from(STANDING) {
                        drive.stop_train();
                    }
                    let mut words = scenario.words.look_up(text.any());
                    if words.is_empty() {
                        "Final destination reached".clone_into(&mut words);
                    }
                    if let Some(career) = &mut task.career {
                        career.finish();
                        words.push('\n');
                        words.push_str(&career.summary());
                    }
                    let (failed, title) = match success {
                        true => (None, "Scenario complete"),
                        false => (Some(words.as_str()), "Scenario failed"),
                    };
                    state.borrow_mut().end(failed, title, &words);
                }
            }
        }
    }

    /// The game's door key: opens the doors on the side of the platform a vehicle is at, or shuts
    /// any that are open. Freight is loaded and unloaded with it too.
    pub fn toggle_doors(&mut self) {
        let Some(train) = &mut self.train else {
            return;
        };
        let platforms = self.task.as_ref().map_or(&[][..], |task| &task.platforms);
        let beside = train.platforms_beside(platforms, &self.source, &self.library);
        let job = self.task.as_ref().and_then(|task| {
            let (instruction, target, _) = task.timetable.current()?;
            Some((instruction.kind, target.picking_up))
        });
        let loaders = self.task.as_ref().map_or(&[][..], |task| &task.loaders);
        let under = train.loaders_over(loaders);
        if let Some(drive) = &mut train.drive {
            drive.toggle_doors(&beside);
            for (vehicle, point) in under {
                let filling = filling(job, point.loads);
                drive.transfer(vehicle, &point, filling);
            }
        }
    }
}

/// Whether the door key fills (rather than empties) at a transfer point: as the current
/// freight job says, or else whether the point loads. `job` is its kind and `PickingUp`.
pub(super) fn filling(job: Option<(InstructionKind, bool)>, loads: bool) -> bool {
    match job {
        Some((InstructionKind::PickUpFuelOrFreight, picking_up)) => picking_up,
        _ => loads,
    }
}

/// Whether a train on `spans` is on some of `marker`.
pub(super) fn touches(spans: &[(Guid, f32, f32)], marker: &[(Guid, f32, f32)]) -> bool {
    marker.iter().any(|&(ribbon, from, to)| {
        let mut spans = spans.iter();
        spans.any(|&(r, a, b)| r == ribbon && a <= to && b >= from)
    })
}

/// Whether both lists have the same vehicles, in any order.
fn same_vehicles(wanted: &[String], own: &[String]) -> bool {
    let sorted = |list: &[String]| {
        let mut list: Vec<_> = list.iter().map(|n| n.trim().to_lowercase()).collect();
        list.sort();
        list
    };
    sorted(wanted) == sorted(own)
}

impl Train {
    /// Shows the timetable what the train does. Returns what comes of it. `boarding` says whether
    /// people still get off, and how long loading takes at the platform.
    fn see(
        &mut self,
        now: f64,
        seconds: f64,
        task: &mut Task,
        (emptying, platform_time): (bool, Option<f64>),
    ) -> Vec<Outcome> {
        let speed = self.signed_speed().abs();
        let spans = self.stock.spans(self.rails());
        let markers = &task.markers;
        let on = |name: &str| {
            let marker = markers.get(name);
            marker.is_some_and(|marker| touches(&spans, marker))
        };
        let shunts = task.timetable.is_shunting();
        let rakes = if shunts { self.rakes() } else { Vec::new() };
        let place = task.timetable.current().map(|(_, target, _)| target);
        let marker = place.and_then(|target| markers.get(&target.entity));
        let carriages = marker.map_or((0, 0), |marker| self.carriages_at(marker));
        let lead = self.end(false).0;
        // Conditions are asked of the script while the rest of the train is looked at.
        let Some(drive) = self.drive.take() else {
            return Vec::new();
        };
        let doors_open = drive.doors_open();
        let transferring = [false, true].map(|filling| drive.transferring(filling));
        let drive = RefCell::new(drive);
        let coupled = |target: &world::Target, done: &[&world::Target]| {
            marshalling::progress(target, done, &rakes, |rake| {
                let marker = markers.get(&target.entity);
                marker.map_or(0, |marker| self.vehicles_on(rake, marker))
            })
        };
        let condition = |name: &str| drive.borrow_mut().test_condition(name);
        let accuracy = |name: &str| {
            let spot = task.stopping.get(name)?;
            Some(self.metres_to(lead, spot, STOPPING_REACH))
        };
        let outcomes = task.timetable.update(
            seconds,
            &Observation {
                speed,
                now,
                on: &on,
                doors_open,
                emptying,
                platform_time,
                coupled: &coupled,
                condition: &condition,
                accuracy: &accuracy,
                carriages,
                transferring: &|filling| transferring[usize::from(filling)].clone(),
            },
        );
        self.drive = Some(drive.into_inner());
        outcomes
    }

    /// Keeps where the trains are for the scenario's script to ask about.
    fn note_whereabouts(&self) {
        let trains = self.others.iter().filter(|other| !other.service.is_empty());
        let trains = std::iter::once(&self.stock).chain(trains);
        let trains = trains.map(|stock| (stock.service.clone(), stock.spans(self.rails())));
        self.whereabouts.replace(trains.collect());
    }

    /// What is round the train, for watching how it is driven.
    fn around(&mut self, boards: &[Spot], dark: bool) -> Around {
        let speed = self.signed_speed();
        let front = speed >= 0.0;
        let lead = self.stock.end(self.rails(), front);
        let behind = self.stock.cars.get(self.driver).map_or(0.0, |c| c.behind);
        let under = self.stock.back(self.rails(), behind);
        let curvature = self.shapes.get(&under.ribbon).map_or(0.0, |(curves, _)| {
            world::signed_curvature_at(curves, under.at)
        });
        Around {
            dark,
            whistle_board: self.is_at_board(lead, boards),
            curvature,
            slope: self.stock.slope(self.rails()),
            metric: self.is_metric(),
        }
    }

    /// Whether a whistle board for trains going the way `lead` faces is within reach of it,
    /// ahead or behind.
    fn is_at_board(&self, lead: TrackFollower, boards: &[Spot]) -> bool {
        if boards.is_empty() {
            return false;
        }
        let mut found = false;
        for behind in [false, true] {
            let mut from = lead;
            if behind {
                from.turn_round();
            }
            let trail = |id| behind && self.stock.trail.contains(&id);
            walk(&self.graph, from, BOARD_REACH, trail, |ribbon, a, b, _| {
                // Walking back, the train goes the other way along the ribbon.
                let forward = (b > a) != behind;
                found |= boards.iter().any(|board| {
                    board.ribbon == ribbon
                        && board.forward == forward
                        && (a.min(b)..=a.max(b)).contains(&board.at)
                });
            });
        }
        found
    }

    /// Metres of track from `lead` to a spot ahead of it or behind, `reach` at most.
    fn metres_to(&self, lead: TrackFollower, spot: &[Spot], reach: f32) -> f32 {
        let mut least = reach;
        for behind in [false, true] {
            let mut from = lead;
            if behind {
                from.turn_round();
            }
            let trail = |id| behind && self.stock.trail.contains(&id);
            walk(&self.graph, from, reach, trail, |ribbon, a, b, covered| {
                let here = spot
                    .iter()
                    .filter(|s| s.ribbon == ribbon && (a.min(b)..=a.max(b)).contains(&s.at));
                for spot in here {
                    least = least.min(covered + (spot.at - a).abs());
                }
            });
        }
        least
    }

    /// How many of the vehicles for passengers are wholly at this marker, and how many there are.
    fn carriages_at(&self, marker: &[(Guid, f32, f32)]) -> (u32, u32) {
        let Some(drive) = &self.drive else {
            return (0, 0);
        };
        let at = self.which_are_on(0, marker);
        let vehicles = at.into_iter().enumerate();
        vehicles
            .filter(|&(index, _)| drive.has_doors(index))
            .fold((0, 0), |(here, all), (_, on)| {
                (here + u32::from(on), all + 1)
            })
    }

    /// The track under the middle of each vehicle, front to back.
    pub(super) fn middles(&self) -> impl Iterator<Item = TrackFollower> {
        let cars = self.stock.cars.iter();
        cars.map(|car| self.stock.back(self.rails(), car.behind))
    }

    /// The vehicles that stand at something that loads or unloads, with that.
    pub(super) fn loaders_over(&self, loaders: &[Loader]) -> Vec<(usize, TransferPoint)> {
        if loaders.is_empty() {
            return Vec::new();
        }
        let vehicles = self.middles().enumerate();
        let over = |(index, middle): (usize, TrackFollower)| {
            let half = self.stock.cars[index].length / 2.0;
            let mut loaders = loaders.iter();
            let loader = loaders.find(|loader| {
                let spot = [loader.spot];
                self.metres_to(middle, &spot, half) < half
            })?;
            Some((index, loader.point))
        };
        vehicles.filter_map(over).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_freight_job_decides_the_direction_of_a_transfer() {
        let unload = Some((InstructionKind::PickUpFuelOrFreight, false));
        assert!(!filling(unload, true));
        assert!(filling(
            Some((InstructionKind::PickUpPassengers, false)),
            true
        ));
        assert!(!filling(None, false));
    }
}

//! What the task list is given of the drive, and what its buttons do.

use script::Recorded;
use world::{Cargo, InstructionKind};

use super::running::filling;
use super::*;
use crate::task_list::{About, Action, Offer};
use crate::timetable::Stage;

/// How far off a signal or points can be for their button to work, metres.
const REACH: f32 = 250.0;

impl RouteView {
    /// The scenario as the task list shows it. `None` without one.
    pub fn about(&self) -> Option<About<'_>> {
        let scenario = self.scenario.as_ref()?;
        Some(About {
            name: &scenario.name,
            briefing: &scenario.briefing,
            start: scenario.start,
            messages: self.kept_messages(),
        })
    }

    /// What the messages that can be played again are called, oldest first.
    fn kept_messages(&self) -> Vec<String> {
        let drive = self.train.as_ref().and_then(|train| train.drive.as_ref());
        let (Some(scenario), Some(drive)) = (&self.scenario, drive) else {
            return Vec::new();
        };
        let state = drive.scenario();
        let state = state.borrow();
        let kept = state.recorded.iter().map(|(at, message)| {
            let minute = (scenario.start + at).rem_euclid(86_400.0) as u32 / 60;
            let time = format!("{:02}:{:02}", minute / 60, minute % 60);
            let words = match message {
                Recorded::Text(_, text) => scenario.words.look_up(text),
                Recorded::Script { .. } => "Message".to_owned(),
            };
            format!("{time}  {words}")
        });
        kept.collect()
    }

    /// Plays a kept message again.
    pub fn play_again(&mut self, message: usize) {
        if let Some(drive) = self.drive_mut() {
            drive.scenario().borrow_mut().play_recorded(message);
        }
    }

    /// The buttons beside the task list, from the top.
    pub fn offers(&mut self) -> Vec<Offer> {
        // With no job at this place, free roam offers to load, or to couple to a train by an end.
        let roams = self.scenario.as_ref().is_none_or(|of| of.free_roam);
        let roaming = || {
            let coupling = || {
                self.can_couple().then_some(Offer {
                    action: Action::Couple,
                    enabled: true,
                })
            };
            roams.then(|| self.roaming_load().or_else(coupling))?
        };
        let mut offers = vec![self.task_offer().or_else(roaming).unwrap_or(Offer {
            action: Action::Nothing,
            enabled: false,
        })];
        let Some(train) = &mut self.train else {
            return offers;
        };
        let mut offer = |action, enabled| offers.push(Offer { action, enabled });
        for behind in [false, true] {
            offer(Action::Pass { behind }, train.is_at_danger(behind, REACH));
        }
        for behind in [false, true] {
            offer(Action::Points { behind }, train.has_points(behind, REACH));
        }
        // Nothing here changes cabs yet.
        offer(Action::ChangeCab, false);
        offers
    }

    /// The button for the work at the place the train is at.
    fn task_offer(&self) -> Option<Offer> {
        let (instruction, target, stage) = self.task.as_ref()?.timetable.current()?;
        let shunting = instruction.kind == InstructionKind::ConsistOperations;
        if stage == Stage::Approaching && !shunting {
            return None;
        }
        let action = match instruction.kind {
            InstructionKind::PickUpPassengers => Action::LoadPassengers,
            InstructionKind::PickUpFuelOrFreight if !target.picking_up => Action::Unload,
            InstructionKind::PickUpFuelOrFreight => {
                let places = &self.train.as_ref()?.chart.places;
                match places.get(&target.entity).and_then(|place| place.cargo) {
                    Some(Cargo::Coal | Cargo::Diesel | Cargo::Water) => Action::Refuel,
                    _ => Action::LoadFreight,
                }
            }
            InstructionKind::StopAt if !target.waypoint && target.min_speed == 0 => Action::Wait,
            InstructionKind::ConsistOperations => match target.operation.as_str() {
                "AddToFront" | "AddToBack" => Action::Couple,
                "Marshall" | "DropOffRailVehicle" => Action::Uncouple,
                _ => return None,
            },
            InstructionKind::StopAt | InstructionKind::Trigger { .. } => return None,
        };
        Some(Offer {
            action,
            enabled: match action {
                Action::LoadPassengers => stage == Stage::Stopped,
                Action::LoadFreight | Action::Refuel | Action::Unload => {
                    stage == Stage::Stopped && self.can_transfer()
                }
                Action::Couple => self.can_couple(),
                Action::Uncouple => target.operation != "Marshall" || stage == Stage::Stopped,
                _ => false,
            },
        })
    }

    /// The button for a transfer point a vehicle is at, while no job at this place has one. The
    /// direction is the one the door key takes, which a job still ahead can decide.
    fn roaming_load(&self) -> Option<Offer> {
        let (train, task) = (self.train.as_ref()?, self.task.as_ref()?);
        let drive = train.drive.as_ref()?;
        let job = task.timetable.current();
        let job = job.map(|(instruction, target, _)| (instruction.kind, target.picking_up));
        let over = train.loaders_over(&task.loaders).into_iter();
        let mut served = over.filter_map(|(vehicle, point)| {
            let fills = filling(job, point.loads);
            let works = drive.can_transfer(vehicle, &point, fills);
            works.then_some((point, fills))
        });
        let (point, fills) = served.next()?;
        let action = match point.cargo {
            _ if !fills => Action::Unload,
            Cargo::Coal | Cargo::Diesel | Cargo::Water => Action::Refuel,
            _ => Action::LoadFreight,
        };
        Some(Offer {
            action,
            // Moving a vehicle that is loaded is an operational error.
            enabled: drive.is_standing(),
        })
    }

    /// Does what a button of the task list says. Returns what to tell the player.
    pub fn act(&mut self, action: Action) -> Option<String> {
        match action {
            Action::LoadPassengers | Action::LoadFreight | Action::Refuel | Action::Unload => {
                self.toggle_doors();
                None
            }
            Action::Pass { behind } => {
                self.request_pass(behind);
                None
            }
            Action::Points { behind } => self.throw_points(behind),
            Action::Couple => self.couple(),
            Action::Uncouple => {
                self.uncoupling = !self.uncoupling;
                None
            }
            _ => None,
        }
    }

    /// Whether a vehicle stands at something that loads or unloads.
    fn can_transfer(&self) -> bool {
        let (Some(train), Some(task)) = (&self.train, &self.task) else {
            return false;
        };
        !train.loaders_over(&task.loaders).is_empty()
    }

    fn can_couple(&self) -> bool {
        self.train.as_ref().is_some_and(Train::can_couple)
    }

    /// Shows this target as the next stop until it is over, or with `None` the current one.
    pub fn pick_task(&mut self, target: Option<(usize, usize)>) {
        if let Some(task) = &mut self.task {
            task.picked = target;
        }
    }
}

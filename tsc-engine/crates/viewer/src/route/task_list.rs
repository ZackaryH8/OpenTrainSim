//! What the task list is given of the drive, and what its buttons do.

use script::Recorded;
use world::{Cargo, InstructionKind};

use super::*;
use crate::task_list::{About, Action, Offer};
use crate::timetable::Stage;

/// How far off a signal or points can be for their button to work, metres.
const REACH: f32 = 250.0;

/// The button to load this.
fn filling_with(cargo: Option<Cargo>) -> Action {
    match cargo {
        Some(Cargo::Coal | Cargo::Diesel | Cargo::Water) => Action::Refuel,
        _ => Action::LoadFreight,
    }
}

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
        let mut offers = Vec::from_iter(self.task_offer());
        // Free roam also offers to load, and to couple to a train by an end.
        if self.scenario.as_ref().is_none_or(|of| of.free_roam) {
            offers.extend(self.roaming_load().map(|action| Offer {
                action,
                enabled: true,
            }));
            offers.extend(self.can_couple().then_some(Offer {
                action: Action::Couple,
                enabled: true,
            }));
        }
        if offers.is_empty() {
            offers.push(Offer {
                action: Action::Nothing,
                enabled: false,
            });
        }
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
        let inside = matches!(self.inside, Some((_, true)));
        let can = train.drive.as_ref().is_some_and(Drive::can_change_cab);
        offer(Action::ChangeCab, inside && can);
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
            InstructionKind::PickUpFuelOrFreight => filling_with(self.cargo_at(&target.entity)),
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

    /// What the place a task names is there to load.
    pub(super) fn cargo_at(&self, place: &str) -> Option<Cargo> {
        self.train.as_ref()?.chart.places.get(place)?.cargo
    }

    /// What can be loaded or unloaded where the train stands: at the first vehicle at a transfer
    /// point that has something to do for it, or else at a platform.
    fn roaming_load(&self) -> Option<Action> {
        let (train, task) = (self.train.as_ref()?, self.task.as_ref()?);
        let drive = train.drive.as_ref()?;
        let mut under = train.loaders_over(&task.loaders).into_iter();
        let served = under.find_map(|(vehicle, point)| {
            let filling = drive.offered(vehicle, &point)?;
            Some((point, filling))
        });
        match served {
            Some((_, false)) => Some(Action::Unload),
            // As in the game, the picture goes by the place of the driver's task, if there is one.
            Some((point, true)) => Some(match task.timetable.current() {
                Some((_, target, _)) => filling_with(self.cargo_at(&target.entity)),
                None => filling_with(Some(point.cargo)),
            }),
            None => {
                let beside = train.platforms_beside(&task.platforms, &self.source, &self.library);
                let mut beside = beside.iter().enumerate();
                beside
                    .any(|(vehicle, side)| side.is_some() && drive.has_doors(vehicle))
                    .then_some(Action::LoadPassengers)
            }
        }
    }

    /// Does what a button of the task list says. Returns what to tell the player.
    pub fn act(&mut self, action: Action) -> Option<String> {
        match action {
            Action::LoadPassengers => {
                self.toggle_doors();
                None
            }
            Action::LoadFreight | Action::Refuel | Action::Unload => {
                self.transfer(action != Action::Unload);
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
            Action::ChangeCab => {
                // Only from the cab itself, as in the game.
                if matches!(self.inside, Some((_, true)))
                    && let Some(drive) = self.drive_mut()
                {
                    drive.cycle_cabs();
                }
                None
            }
            _ => None,
        }
    }

    /// Fills the vehicles that stand at something that does that, or empties them.
    fn transfer(&mut self, filling: bool) {
        let (Some(train), Some(task)) = (&mut self.train, &self.task) else {
            return;
        };
        let under = train.loaders_over(&task.loaders);
        if let Some(drive) = &mut train.drive {
            for (vehicle, point) in under {
                drive.transfer(vehicle, &point, filling);
            }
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

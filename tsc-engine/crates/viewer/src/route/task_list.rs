//! What the task list is given of the drive, and what its buttons do.

use world::{Cargo, InstructionKind};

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
        })
    }

    /// The buttons beside the task list, from the top.
    pub fn offers(&mut self) -> Vec<Offer> {
        // With nothing to do at this place, a train by an end can still be coupled to.
        let coupling = self.can_couple().then_some(Offer {
            action: Action::Couple,
            enabled: true,
        });
        let mut offers = vec![self.task_offer().or(coupling).unwrap_or(Offer {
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
        // Freight is loaded by standing there, so that button only says what is to be done.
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
                Action::Couple => self.can_couple(),
                Action::Uncouple => target.operation != "Marshall" || stage == Stage::Stopped,
                _ => false,
            },
        })
    }

    /// Does what a button of the task list says. Returns what to tell the player.
    pub fn act(&mut self, action: Action) -> Option<String> {
        match action {
            Action::LoadPassengers => {
                self.toggle_doors();
                None
            }
            Action::Pass { behind } => self.request_pass(behind),
            Action::Points { behind } => self.throw_points(behind),
            Action::Couple => self.couple(),
            Action::Uncouple => {
                self.uncoupling = !self.uncoupling;
                None
            }
            _ => None,
        }
    }

    fn can_couple(&self) -> bool {
        self.train.as_ref().is_some_and(Train::can_couple)
    }

    /// Shows this target as the next stop until it is over.
    pub fn pick_task(&mut self, target: (usize, usize)) {
        if let Some(task) = &mut self.task {
            task.picked = Some(target);
        }
    }
}

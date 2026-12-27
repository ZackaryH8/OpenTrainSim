//! What the player is told to do next.

use super::*;

/// What the player is to do now.
#[derive(Debug, Clone, PartialEq)]
pub struct Objective {
    /// Such as "Stop at".
    pub action: &'static str,
    pub place: String,
    /// The marker.
    pub entity: String,
    /// What to do once there.
    pub doing: Option<String>,
    /// When to be there, seconds after the scenario's start, if it is timed.
    pub due: Option<f32>,
}

/// The game's key for loading, which works the doors too.
const LOAD_KEY: &str = "T";

fn must_stop(target: &Target) -> bool {
    !target.waypoint && target.min_speed == 0
}

impl Timetable {
    /// The next place to go. `doors` is the key that works them.
    pub fn objective(&self, doors: Option<&str>) -> Option<Objective> {
        self.objective_at(self.next()?, doors)
    }

    /// The same for any of the targets.
    pub fn objective_at(
        &self,
        (index, at): (usize, usize),
        doors: Option<&str>,
    ) -> Option<Objective> {
        let instruction = self.instructions.get(index)?;
        let target = instruction.targets.get(at)?;
        let current = (index, at) == (self.current, self.target);
        let (action, doing) = match instruction.kind {
            InstructionKind::PickUpPassengers => {
                let left = (self.loading_time() - self.waited).max(0.0);
                let loading = current && self.stage == Stage::Loading;
                let doing = match doors {
                    _ if loading && left > 0.0 => format!("Loading: {left:.0} s"),
                    _ if loading => "Wait for the signal to go".to_owned(),
                    Some(key) => format!("Stop and open the doors ({key})"),
                    None => "Stop to load passengers".to_owned(),
                };
                ("Call at", Some(doing))
            }
            InstructionKind::PickUpFuelOrFreight => {
                let (action, doing) = match target.picking_up {
                    true => ("Load at", "Loading"),
                    false => ("Unload at", "Unloading"),
                };
                let doing = match self.stage {
                    Stage::Loading if current => doing.to_owned(),
                    _ => format!("Stop there and press {LOAD_KEY}"),
                };
                (action, Some(doing))
            }
            InstructionKind::ConsistOperations => {
                let count = target.vehicles.len();
                let doing = |what: &str| {
                    let vehicles = if count == 1 { "vehicle" } else { "vehicles" };
                    Some(format!("{what} {count} {vehicles}"))
                };
                match target.operation.as_str() {
                    "AddToFront" => ("Couple at", doing("Add to the front:")),
                    "AddToBack" => ("Couple at", doing("Add to the back:")),
                    "DropOffRailVehicle" => ("Uncouple at", doing("Drop off")),
                    "Marshall" => ("Marshall at", doing("Make one train of")),
                    _ => ("Stop at", None),
                }
            }
            _ if !must_stop(target) => ("Pass", None),
            _ => ("Stop at", None),
        };
        let due = target
            .timetabled
            .then_some(target.due - target.duration as f32);
        Some(Objective {
            action,
            place: target.name.clone(),
            entity: target.entity.clone(),
            doing,
            due,
        })
    }
}

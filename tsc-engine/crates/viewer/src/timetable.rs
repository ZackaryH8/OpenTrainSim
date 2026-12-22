//! What the scenario has the player do, one instruction at a time.
//!
//! In order, each waiting for the one before. A stop is made by standing with any part of the
//! train on the named marker; a waypoint, or a place with a speed to pass it at, only has to be
//! reached. Passenger loading takes the target's `Duration` if that is over [`LOADING`]
//! seconds, else [`LOADING`], with the doors open if the train has any (spec: Q78).
//! ASSUMPTION(Q78): the platform's own loading time, which the game also considers, is not read,
//! nor is the entity time of fuel and freight stops, which ignore `Duration`: they take
//! [`LOADING`].

use world::{Instruction, InstructionKind, LocalisedText, Target};

/// Seconds passenger loading takes at least.
const LOADING: f64 = 35.0;

/// What the train is doing.
pub struct Observation<'a> {
    pub stopped: bool,
    /// Whether any part of the train is on the marker of this name.
    pub on: &'a dyn Fn(&str) -> bool,
    /// Whether a door is open; `None` if the driver has no door control.
    pub doors_open: Option<bool>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    /// For the scenario script's `OnEvent`.
    Event(String),
    /// To show the player.
    Message(LocalisedText),
}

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
    /// Seconds since midnight; 0 if not timed.
    pub due: i32,
}

fn must_stop(target: &Target) -> bool {
    !target.waypoint && target.min_speed == 0
}

#[derive(Debug)]
pub struct Timetable {
    instructions: Vec<Instruction>,
    current: usize,
    target: usize,
    /// Seconds a trigger has waited, or loading has taken.
    waited: f64,
}

impl Timetable {
    pub fn new(instructions: &[Instruction]) -> Self {
        Self {
            instructions: instructions.iter().filter(|i| i.active).cloned().collect(),
            current: 0,
            target: 0,
            waited: 0.0,
        }
    }

    fn loading_time(&self) -> f64 {
        self.instructions
            .get(self.current)
            .and_then(|i| i.targets.get(self.target))
            .map(|target| f64::from(target.duration))
            .filter(|&seconds| seconds > LOADING)
            .unwrap_or(LOADING)
    }

    /// `seconds` have passed.
    pub fn update(&mut self, seconds: f64, see: &Observation<'_>) -> Vec<Outcome> {
        let loading_time = self.loading_time();
        let Some(instruction) = self.instructions.get(self.current) else {
            return Vec::new();
        };
        let target = instruction.targets.get(self.target);
        let there = |stop: bool| {
            target.is_none_or(|target| (see.on)(&target.entity) && (see.stopped || !stop))
        };
        let reached = match instruction.kind {
            InstructionKind::Trigger { .. } => {
                self.waited += seconds;
                self.waited > f64::from(instruction.delay_seconds)
            }
            // ASSUMPTION(Q80): coupling work is done by stopping, as coupling is not
            // simulated.
            InstructionKind::StopAt | InstructionKind::ConsistOperations => {
                there(target.is_some_and(must_stop))
            }
            InstructionKind::PickUpPassengers => {
                let open = see.doors_open;
                if there(true) && open != Some(false) {
                    self.waited += seconds;
                }
                self.waited >= loading_time && open != Some(true)
            }
            InstructionKind::PickUpFuelOrFreight => {
                if there(true) {
                    self.waited += seconds;
                }
                // The target entity's own time decides, not `Duration`; that is not read yet.
                self.waited >= LOADING
            }
        };
        if !reached {
            return Vec::new();
        }
        self.waited = 0.0;
        self.target += 1;
        if self.target < instruction.targets.len() {
            return Vec::new();
        }
        self.target = 0;
        self.current += 1;
        let mut outcomes = Vec::new();
        if !instruction.success_text.any().is_empty() {
            outcomes.push(Outcome::Message(instruction.success_text.clone()));
        }
        if !instruction.success_event.is_empty() {
            outcomes.push(Outcome::Event(instruction.success_event.clone()));
        }
        outcomes
    }

    /// The next place to go, looking past triggers. `doors` is the key that works them.
    pub fn objective(&self, doors: Option<&str>) -> Option<Objective> {
        let (instruction, target) = self
            .instructions
            .iter()
            .enumerate()
            .skip(self.current)
            .find_map(|(index, instruction)| {
                let at = if index == self.current {
                    self.target
                } else {
                    0
                };
                Some((instruction, instruction.targets.get(at)?))
            })?;
        let (action, doing, due) = match instruction.kind {
            InstructionKind::PickUpPassengers => {
                let left = (self.loading_time() - self.waited).max(0.0);
                let doing = match doors {
                    _ if self.waited > 0.0 && left > 0.0 => format!("Loading: {left:.0} s"),
                    Some(key) if self.waited > 0.0 => format!("Close the doors ({key})"),
                    Some(key) => format!("Stop and open the doors ({key})"),
                    None => "Stop to load passengers".to_owned(),
                };
                ("Call at", Some(doing), instruction.arrive)
            }
            InstructionKind::PickUpFuelOrFreight => ("Load at", None, instruction.arrive),
            _ if !must_stop(target) => ("Pass", None, instruction.arrive),
            _ => ("Stop at", None, instruction.arrive),
        };
        Some(Objective {
            action,
            place: target.name.clone(),
            entity: target.entity.clone(),
            doing,
            due,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loading_takes_the_duration_only_over_35_seconds() {
        let stop = target("platform", false);
        let table = |duration| {
            let mut stop = stop.clone();
            stop.duration = duration;
            Timetable::new(&[instruction(
                InstructionKind::PickUpPassengers,
                "",
                vec![stop],
            )])
        };
        assert_eq!(table(0).loading_time(), 35.0);
        assert_eq!(table(20).loading_time(), 35.0);
        assert_eq!(table(35).loading_time(), 35.0);
        assert_eq!(table(90).loading_time(), 90.0);
    }

    fn target(name: &str, waypoint: bool) -> Target {
        Target {
            name: name.into(),
            entity: name.into(),
            timetabled: false,
            waypoint,
            performance: 0,
            min_speed: 0,
            duration: 0,
            due: 0.0,
            operation: "Default".into(),
            vehicles: Vec::new(),
        }
    }

    fn instruction(kind: InstructionKind, event: &str, targets: Vec<Target>) -> Instruction {
        Instruction {
            kind,
            targets,
            text: LocalisedText::default(),
            success_text: LocalisedText::default(),
            failure_text: LocalisedText::default(),
            success_event: event.into(),
            failure_event: String::new(),
            delay_seconds: 2,
            active: true,
            arrive: 0,
            depart: 0,
        }
    }

    fn see(t: &mut Timetable, stopped: bool, on: &str, doors: Option<bool>) -> Vec<Outcome> {
        t.update(
            5.0,
            &Observation {
                stopped,
                on: &|name| name == on,
                doors_open: doors,
            },
        )
    }

    #[test]
    fn runs_in_order() {
        let event = |name: &str| vec![Outcome::Event(name.into())];
        let mut t = Timetable::new(&[
            instruction(
                InstructionKind::Trigger { start_time: 0.0 },
                "go",
                Vec::new(),
            ),
            instruction(InstructionKind::StopAt, "passed", vec![target("A", true)]),
            instruction(
                InstructionKind::PickUpPassengers,
                "end",
                vec![target("B", false)],
            ),
        ]);
        assert_eq!(t.objective(None).unwrap().place, "A");
        assert_eq!(see(&mut t, false, "", None), event("go"));
        assert!(see(&mut t, false, "B", None).is_empty());
        assert_eq!(see(&mut t, false, "A", None), event("passed"));
        // Running through does not call there, nor does standing with the doors shut.
        assert!(see(&mut t, false, "B", Some(true)).is_empty());
        assert!(see(&mut t, true, "B", Some(false)).is_empty());
        // Loading takes 35 seconds, and the doors have to be shut after.
        for _ in 0..7 {
            assert!(see(&mut t, true, "B", Some(true)).is_empty());
        }
        assert_eq!(see(&mut t, true, "B", Some(false)), event("end"));
        assert_eq!(t.objective(None), None);
    }
}

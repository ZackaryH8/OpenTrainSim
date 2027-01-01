//! What the scenario has the player do, one instruction at a time.
//!
//! The rules are in the spec (`scenarios.md`): of the active instructions that are left, the one
//! with the highest activation level is worked on, the first of them if several share it. Its
//! targets are done in order. A target that fails does not end the instruction; the last one says
//! whether the instruction succeeded. When none is left, the driver's destination ends the
//! scenario, which is a success if no target failed.
//!
//! This file holds the [`Timetable`] and coupling jobs, which are done when the vehicles have been
//! in the right trains at the right place for [`SETTLED`] ([`crate::marshalling`]). `stops` has the
//! kinds of stop, and `objective` what the player is told.

use std::collections::HashMap;

use crate::career::Task;
use crate::marshalling::Progress;
use world::{Instruction, InstructionKind, LocalisedText, Target};

mod keep;
mod objective;
mod stops;

/// Seconds the vehicles of a coupling job have to be as asked before it counts.
const SETTLED: f64 = 1.0;

/// Slower than this, metres per second, is standing.
const STANDING: f32 = 0.1;

/// Seconds loading takes at the least, and where nothing else is said.
const BOARDING: f64 = 30.0;

/// What the train is doing.
pub struct Observation<'a> {
    /// Metres per second, whichever way it goes.
    pub speed: f32,
    /// Seconds since the scenario started.
    pub now: f64,
    /// Whether any part of the train is on the marker of this name.
    pub on: &'a dyn Fn(&str) -> bool,
    /// Whether a door is open; `None` if the train has no door controls.
    pub doors_open: Option<bool>,
    /// People still have to get off before others get on.
    pub emptying: bool,
    /// Seconds loading takes at the platform the train loads at, if there is one.
    pub platform_time: Option<f64>,
    /// How far a coupling job has got, given those of the same instruction that are done.
    pub coupled: &'a dyn Fn(&Target, &[&Target]) -> Progress,
    /// What the scenario script says of a condition: 0 not yet, 1 met, 2 failed.
    pub condition: &'a dyn Fn(&str) -> i32,
    /// Metres from the marker of this name, if it is a stopping point.
    pub accuracy: &'a dyn Fn(&str) -> Option<f32>,
    /// The carriages for passengers at the platform, and all there are.
    pub carriages: (u32, u32),
    /// The numbers of the vehicles freight or fuel goes into, or with `false` out of.
    pub transferring: &'a dyn Fn(bool) -> Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    /// For the scenario script's `OnEvent`.
    Event(String),
    /// To show the player.
    Message {
        title: &'static str,
        text: LocalisedText,
        /// The player can play it again.
        keep: bool,
    },
    /// For the score of a career scenario.
    Score(Task),
    /// The passengers are in: the doors shut by themselves.
    ShutDoors,
    /// A stop for passengers went well: there are people in the train from now on, or none.
    Seated(bool),
    /// The emergency brake goes on.
    StopTrain,
    /// The scenario is over.
    Ended {
        success: bool,
        /// Empty for the game's own words.
        text: LocalisedText,
    },
}

/// How far a stop has got.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub enum Stage {
    /// Not on the marker yet.
    Approaching,
    /// On the marker, still moving.
    Arrived,
    /// Standing on it, waiting for a door to open or a condition.
    Stopped,
    /// Loading, or standing for as long as the stop takes.
    Loading,
}

/// What a target does this tick.
enum Step {
    Wait,
    Done,
    /// Failed, with what the score makes of it.
    Fail(Option<Task>),
}

/// What the timetable knows about a marker.
#[derive(Debug, Clone, Copy, Default)]
pub struct Marker {
    /// Its `WaitTime`, seconds.
    pub wait: i32,
    /// Metres, if it is a plain marker: not a platform, siding or destination.
    pub plain_length: Option<f32>,
}

/// The scenario a timetable belongs to.
#[derive(Debug, Default)]
pub struct Setting {
    /// It is a career one, which scores lateness instead of failing it.
    pub career: bool,
    /// Where the driver's task ends.
    pub destination: Option<Target>,
    /// The markers, by name.
    pub markers: HashMap<String, Marker>,
}

#[derive(Debug)]
pub struct Timetable {
    instructions: Vec<Instruction>,
    setting: Setting,
    /// Whether each instruction is over.
    over: Vec<bool>,
    /// `instructions.len()` when all are over.
    current: usize,
    target: usize,
    /// Seconds a trigger has waited, or loading has taken.
    waited: f64,
    /// Seconds loading takes this time.
    loads_for: f64,
    /// The vehicles the current instruction has seen loaded or unloaded.
    served: Vec<String>,
    stage: Stage,
    /// Seconds after the start the train stood at the place, and began to load.
    stood: f64,
    ticked: f64,
    /// Seconds each target of a coupling job has been as asked.
    settled: Vec<f64>,
    /// How each target of each instruction went. `None` until it is over.
    results: Vec<Vec<Option<bool>>>,
    /// The place and words of the instruction done last, and whether they are of success.
    last: Option<(Option<String>, usize)>,
    /// The scenario is over.
    ended: bool,
}

impl Timetable {
    pub fn new(instructions: &[Instruction], setting: Setting) -> Self {
        let instructions: Vec<_> = instructions.iter().filter(|i| i.active).cloned().collect();
        let mut table = Self {
            results: instructions
                .iter()
                .map(|instruction| vec![None; instruction.targets.len()])
                .collect(),
            over: vec![false; instructions.len()],
            instructions,
            setting,
            current: 0,
            target: 0,
            waited: 0.0,
            loads_for: BOARDING,
            served: Vec::new(),
            stage: Stage::Approaching,
            stood: 0.0,
            ticked: 0.0,
            settled: Vec::new(),
            last: None,
            ended: false,
        };
        table.current = table.order().next().unwrap_or(table.instructions.len());
        table
    }

    /// The instructions that are left, in the order they are worked on.
    fn order(&self) -> impl Iterator<Item = usize> + use<> {
        let left = (0..self.instructions.len()).filter(|&at| !self.over[at]);
        let mut left: Vec<_> = left.collect();
        left.sort_by_key(|&at| std::cmp::Reverse(self.instructions[at].activation_level));
        left.into_iter()
    }

    /// Every instruction, with how each of its targets went: `None` for what is still to do.
    pub fn progress(&self) -> impl Iterator<Item = (&Instruction, &[Option<bool>])> {
        let results = self.results.iter().map(Vec::as_slice);
        self.instructions.iter().zip(results)
    }

    /// Whether the instruction being worked on is a coupling job.
    pub fn is_shunting(&self) -> bool {
        let instruction = self.instructions.get(self.current);
        instruction.is_some_and(|i| i.kind == InstructionKind::ConsistOperations)
    }

    /// The numbers of the vehicles the coupling job being worked on is about, if it is one.
    pub fn to_couple(&self) -> Vec<&str> {
        let instruction = self.instructions.get(self.current);
        let instruction = instruction.filter(|_| self.is_shunting());
        let targets = instruction.into_iter().flat_map(|i| &i.targets);
        let vehicles = targets.flat_map(|target| &target.vehicles);
        vehicles.map(String::as_str).collect()
    }

    /// Shows a target the scenario had hidden: `index` counts the targets of all instructions,
    /// from 0. False if there is none.
    pub fn unhide(&mut self, index: usize) -> bool {
        let targets = self.instructions.iter_mut().flat_map(|i| &mut i.targets);
        let target = targets.into_iter().nth(index);
        target.map(|target| target.hidden = false).is_some()
    }

    /// `seconds` have passed.
    pub fn update(&mut self, seconds: f64, see: &Observation<'_>) -> Vec<Outcome> {
        if self.ended {
            return Vec::new();
        }
        let Some(instruction) = self.instructions.get(self.current) else {
            return self.arrive(see);
        };
        match instruction.kind {
            InstructionKind::ConsistOperations => return self.shunting(seconds, see),
            InstructionKind::Trigger { .. } => {
                self.waited += seconds;
                if self.waited > f64::from(instruction.delay_seconds) {
                    return self.finish(true);
                }
                return Vec::new();
            }
            _ => {}
        }
        // An instruction whose places the route lacks has nothing to do.
        let Some(target) = instruction.targets.get(self.target).cloned() else {
            return self.finish(true);
        };
        let name = instruction.condition.clone();
        let condition = || match name.as_str() {
            "" => 1,
            name => (see.condition)(name),
        };
        let kind = instruction.kind;
        let here = (see.on)(&target.entity);
        let mut outcomes = Vec::new();
        let step = match kind {
            InstructionKind::PickUpPassengers => {
                self.passengers(seconds, here, see, &target, &condition, &mut outcomes)
            }
            InstructionKind::PickUpFuelOrFreight => {
                self.freight(here, see, &target, &condition, &mut outcomes)
            }
            _ => self.stop_at(here, see, &target, &condition, &mut outcomes),
        };
        let succeeded = match step {
            Step::Wait => return outcomes,
            Step::Done => true,
            Step::Fail(task) => {
                outcomes.extend(task.map(Outcome::Score));
                false
            }
        };
        outcomes.extend(self.finish(succeeded));
        outcomes
    }

    /// All instructions are over: the driver's destination ends the scenario, at once if the last
    /// of them was there.
    fn arrive(&mut self, see: &Observation<'_>) -> Vec<Outcome> {
        let Some(destination) = &self.setting.destination else {
            return Vec::new();
        };
        let there = |(entity, _): &(Option<String>, usize)| {
            entity.as_deref() == Some(destination.entity.as_str())
        };
        if !self.last.as_ref().is_some_and(there) && !(see.on)(&destination.entity) {
            return Vec::new();
        }
        let success = !self.results.iter().flatten().any(|r| *r == Some(false));
        let text = self
            .last
            .as_ref()
            .map(|&(_, at)| self.instructions[at].last_words(success).0.clone());
        self.ended = true;
        vec![Outcome::Ended {
            success,
            text: text.unwrap_or_default(),
        }]
    }

    /// One tick of a coupling job.
    fn shunting(&mut self, seconds: f64, see: &Observation<'_>) -> Vec<Outcome> {
        let Some(instruction) = self.instructions.get(self.current) else {
            return Vec::new();
        };
        let targets = &instruction.targets;
        // An instruction with nothing to do is done.
        if targets.is_empty() {
            return self.finish(true);
        }
        self.settled.resize(targets.len(), 0.0);
        let over: Vec<bool> = (0..targets.len()).map(|at| self.is_over(at)).collect();
        let done = targets.iter().zip(&over).filter(|(_, over)| **over);
        let done: Vec<&Target> = done.map(|(target, _)| target).collect();
        let mut finished = None;
        let mut stage = Stage::Approaching;
        // The game goes through them from the last.
        for at in (0..targets.len()).rev() {
            if over[at] || instruction.in_order && at != self.target {
                continue;
            }
            let mut progress = (see.coupled)(&targets[at], &done);
            let mut condition = 1;
            if progress == Progress::Done && !instruction.condition.is_empty() {
                condition = (see.condition)(&instruction.condition);
                if condition == 0 {
                    progress = Progress::Reached;
                }
            }
            if progress == Progress::Done {
                self.settled[at] += seconds;
                if self.settled[at] > SETTLED {
                    finished = finished.or(Some((at, condition == 1)));
                }
            } else {
                self.settled[at] = 0.0;
            }
            if at == self.target {
                stage = match progress {
                    Progress::NotYet if !(see.on)(&targets[at].entity) => Stage::Approaching,
                    Progress::NotYet => Stage::Arrived,
                    Progress::Reached | Progress::Done => Stage::Stopped,
                };
            }
        }
        self.stage = stage;
        let Some((at, succeeded)) = finished else {
            return Vec::new();
        };
        let mut outcomes = Vec::new();
        if let Some(accuracy) = (see.accuracy)(&targets[at].entity) {
            outcomes.push(Outcome::Score(Task::Stop {
                place: targets[at].name.clone(),
                times: None,
                carriages: None,
                accuracy: Some(accuracy),
            }));
        }
        let count = targets.len();
        self.target = at;
        self.results[self.current][at] = Some(succeeded);
        // On to the first that is left, or the next instruction.
        match (0..count).find(|&at| !self.is_over(at)) {
            Some(left) => {
                self.target = left;
                self.stage = Stage::Approaching;
            }
            None => {
                let last = self.results[self.current][count - 1] == Some(true);
                self.target = count - 1;
                outcomes.extend(self.finish(last));
            }
        }
        outcomes
    }

    /// Whether this target of the current instruction is over.
    fn is_over(&self, target: usize) -> bool {
        let results = self.results.get(self.current);
        results.and_then(|results| results.get(target)) != Some(&None)
    }

    /// Moves on to the next target, or the next instruction; what that raises.
    fn finish(&mut self, succeeded: bool) -> Vec<Outcome> {
        let Some(instruction) = self.instructions.get(self.current) else {
            return Vec::new();
        };
        self.waited = 0.0;
        self.settled.clear();
        self.stage = Stage::Approaching;
        if let Some(result) = self.results[self.current].get_mut(self.target) {
            *result = Some(succeeded);
        }
        self.target += 1;
        if self.target < instruction.targets.len() {
            return Vec::new();
        }
        let place = instruction.targets.last();
        self.last = Some((place.map(|target| target.entity.clone()), self.current));
        let mut outcomes = Vec::new();
        let (text, keep) = instruction.last_words(succeeded);
        let (title, event) = if succeeded {
            ("Instruction complete", &instruction.success_event)
        } else {
            ("Failed", &instruction.failure_event)
        };
        let title = match instruction.kind {
            InstructionKind::Trigger { .. } => "",
            _ => title,
        };
        // The text of the scenario's last task is that of its end.
        if !text.any().is_empty() && !self.is_final_stop() {
            outcomes.push(Outcome::Message {
                title,
                text: text.clone(),
                keep,
            });
        }
        if succeeded && instruction.kind == InstructionKind::PickUpPassengers {
            outcomes.push(Outcome::Seated(!instruction.unloads));
        }
        if instruction.stops_train {
            outcomes.push(Outcome::StopTrain);
        }
        if !event.is_empty() {
            outcomes.push(Outcome::Event(event.clone()));
        }
        self.over[self.current] = true;
        self.served.clear();
        self.target = 0;
        self.current = self.order().next().unwrap_or(self.instructions.len());
        outcomes
    }

    /// Whether the current instruction is the last of all and ends at the driver's destination.
    fn is_final_stop(&self) -> bool {
        let last = self.instructions.last().and_then(|i| i.targets.last());
        self.current + 1 == self.instructions.len()
            && last.is_some_and(|last| {
                let destination = self.setting.destination.as_ref();
                destination.is_some_and(|destination| destination.entity == last.entity)
            })
    }

    /// The target being worked on, and how far that has got.
    pub fn current(&self) -> Option<(&Instruction, &Target, Stage)> {
        let instruction = self.instructions.get(self.current)?;
        Some((
            instruction,
            instruction.targets.get(self.target)?,
            self.stage,
        ))
    }

    /// The next target to go to, looking past triggers: its instruction, and which of its targets.
    pub fn next(&self) -> Option<(usize, usize)> {
        self.order().find_map(|index| {
            let at = if index == self.current {
                self.target
            } else {
                0
            };
            (at < self.instructions[index].targets.len()).then_some((index, at))
        })
    }

    /// The targets still to go to, in the order they are worked on, then the driver's destination.
    /// With the kind of the instruction of each.
    pub fn places_left(&self) -> impl Iterator<Item = (Option<InstructionKind>, &Target)> {
        let targets = self.order().flat_map(|index| {
            let instruction = &self.instructions[index];
            let left = instruction.targets.iter().zip(&self.results[index]);
            let left = left.filter(|(_, result)| result.is_none());
            left.map(|(target, _)| (Some(instruction.kind), target))
        });
        targets.chain(self.setting.destination.iter().map(|target| (None, target)))
    }

    /// A target, and the kind of its instruction.
    pub fn target(&self, (index, at): (usize, usize)) -> Option<(InstructionKind, &Target)> {
        let instruction = self.instructions.get(index)?;
        Some((instruction.kind, instruction.targets.get(at)?))
    }

    /// When the train stood at this target, seconds after the scenario's start, if it is the one
    /// worked on and the train stands there, and how much of the loading there is done, 0 to 1.
    pub fn stop_made(&self, at: (usize, usize)) -> Option<(f64, Option<f32>)> {
        let here = at == (self.current, self.target) && self.stage >= Stage::Stopped;
        let (kind, _) = self.target(at).filter(|_| here)?;
        let loads = kind == InstructionKind::PickUpPassengers && self.stage == Stage::Loading;
        let share = (self.waited / self.loads_for.max(0.1)).min(1.0) as f32;
        Some((self.stood, loads.then_some(share)))
    }

    /// Whether this target is still to do.
    pub fn is_pending(&self, (instruction, target): (usize, usize)) -> bool {
        let results = self.results.get(instruction);
        results.and_then(|results| results.get(target)) == Some(&None)
    }
}

#[cfg(test)]
mod tests;

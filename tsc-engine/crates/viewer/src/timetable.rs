//! What the scenario has the player do, one instruction at a time.
//!
//! In order, each waiting for the one before. A stop is made by standing with any part of the
//! train on the named marker; a waypoint, or a place with a speed to pass it at, only has to be
//! reached.
//!
//! Passenger stops follow the game's states (spec: Q78): arrived (a part of the train on the
//! marker), stopped (under 0.1 m/s), loading (a door opened; a train with no doors loads as
//! soon as it has stopped), then done once the loading time has passed and the doors are shut.
//! Pulling off the marker before that fails the instruction. Loading takes the target's
//! `Duration` if that is over [`LOADING`] seconds, else the marker's own wait time if it has
//! one, else [`LOADING`].
//! ASSUMPTION(Q78): the entity time of fuel and freight stops, which ignore `Duration`, is not
//! read: they take [`LOADING`].
//!
//! Coupling jobs are done when the vehicles have been in the right trains at the right place for
//! [`SETTLED`] ([`crate::marshalling`]), in any order unless the job sets one.
//! ASSUMPTION(Q92): arriving late does not fail a stop, and doors left open do not end it.

use std::collections::HashMap;

use crate::marshalling::Progress;
use world::{Instruction, InstructionKind, LocalisedText, Target};

/// Seconds the vehicles of a coupling job have to be as asked before it counts.
const SETTLED: f64 = 1.0;

/// Seconds passenger loading takes at least.
const LOADING: f64 = 35.0;

/// What the train is doing.
pub struct Observation<'a> {
    pub stopped: bool,
    /// Whether any part of the train is on the marker of this name.
    pub on: &'a dyn Fn(&str) -> bool,
    /// Whether a door is open; `None` if the driver has no door control.
    pub doors_open: Option<bool>,
    /// How far a coupling job has got, given those of the same instruction that are done.
    pub coupled: &'a dyn Fn(&Target, &[&Target]) -> Progress,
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
    /// When to be there, seconds after the scenario's start, if it is timed.
    pub due: Option<f32>,
}

fn must_stop(target: &Target) -> bool {
    !target.waypoint && target.min_speed == 0
}

/// How far a stop has got.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Stage {
    /// Not on the marker yet.
    Approaching,
    /// On the marker, still moving.
    Arrived,
    /// Standing on it, waiting for a door to open.
    Stopped,
    /// Loading.
    Loading,
}

/// What a passenger stop does this tick.
enum Step {
    Wait,
    Done,
    Fail,
}

#[derive(Debug)]
pub struct Timetable {
    instructions: Vec<Instruction>,
    current: usize,
    target: usize,
    /// Seconds a trigger has waited, or loading has taken.
    waited: f64,
    stage: Stage,
    /// Seconds each target of a coupling job has been as asked.
    settled: Vec<f64>,
    /// The wait time of each marker, seconds.
    waits: HashMap<String, i32>,
    /// How each target of each instruction went. `None` until it is over.
    results: Vec<Vec<Option<bool>>>,
}

impl Timetable {
    /// `waits` is the `WaitTime` of the markers by name.
    pub fn new(instructions: &[Instruction], waits: HashMap<String, i32>) -> Self {
        let instructions: Vec<_> = instructions.iter().filter(|i| i.active).cloned().collect();
        Self {
            results: instructions
                .iter()
                .map(|instruction| vec![None; instruction.targets.len()])
                .collect(),
            instructions,
            current: 0,
            target: 0,
            waited: 0.0,
            stage: Stage::Approaching,
            settled: Vec::new(),
            waits,
        }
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

    fn loading_time(&self) -> f64 {
        let Some(target) = self
            .instructions
            .get(self.current)
            .and_then(|i| i.targets.get(self.target))
        else {
            return LOADING;
        };
        let own = self.waits.get(&target.entity).copied().unwrap_or(0);
        [target.duration, own]
            .into_iter()
            .map(f64::from)
            .find(|&seconds| seconds > LOADING)
            .or_else(|| (own > 0).then(|| f64::from(own)))
            .unwrap_or(LOADING)
    }

    /// `seconds` have passed.
    pub fn update(&mut self, seconds: f64, see: &Observation<'_>) -> Vec<Outcome> {
        let loading_time = self.loading_time();
        let Some(instruction) = self.instructions.get(self.current) else {
            return Vec::new();
        };
        if instruction.kind == InstructionKind::ConsistOperations {
            return self.shunting(seconds, see);
        }
        let target = instruction.targets.get(self.target);
        let there = |stop: bool| {
            target.is_none_or(|target| (see.on)(&target.entity) && (see.stopped || !stop))
        };
        // Passenger stops go through theirs below.
        if instruction.kind != InstructionKind::PickUpPassengers {
            self.stage = match target {
                Some(target) if (see.on)(&target.entity) && see.stopped => Stage::Stopped,
                Some(target) if (see.on)(&target.entity) => Stage::Arrived,
                _ => Stage::Approaching,
            };
        }
        let reached = match instruction.kind {
            InstructionKind::Trigger { .. } => {
                self.waited += seconds;
                self.waited > f64::from(instruction.delay_seconds)
            }
            InstructionKind::StopAt => there(target.is_some_and(must_stop)),
            // Above.
            InstructionKind::ConsistOperations => return Vec::new(),
            InstructionKind::PickUpPassengers => {
                let here = target.is_none_or(|target| (see.on)(&target.entity));
                match self.passengers(seconds, here, see, loading_time) {
                    Step::Wait => false,
                    Step::Done => true,
                    Step::Fail => return self.finish(false),
                }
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
        self.finish(true)
    }

    /// One tick of a coupling job.
    fn shunting(&mut self, seconds: f64, see: &Observation<'_>) -> Vec<Outcome> {
        let Some(instruction) = self.instructions.get(self.current) else {
            return Vec::new();
        };
        let targets = &instruction.targets;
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
            let progress = (see.coupled)(&targets[at], &done);
            if progress == Progress::Done {
                self.settled[at] += seconds;
                if self.settled[at] > SETTLED {
                    finished = finished.or(Some(at));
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
        // An instruction with nothing to do is done.
        if targets.is_empty() {
            return self.finish(true);
        }
        self.stage = stage;
        let Some(at) = finished else {
            return Vec::new();
        };
        if let Some(result) = self.results[self.current].get_mut(at) {
            *result = Some(true);
        }
        // On to the first that is left, or the next instruction.
        let left = (0..targets.len()).find(|&at| !self.is_over(at));
        match left {
            Some(left) => {
                self.target = left;
                self.stage = Stage::Approaching;
                Vec::new()
            }
            None => {
                self.target = targets.len() - 1;
                self.finish(true)
            }
        }
    }

    /// Whether this target of the current instruction is over.
    fn is_over(&self, target: usize) -> bool {
        let results = self.results.get(self.current);
        results.and_then(|results| results.get(target)) != Some(&None)
    }

    /// One tick of a passenger stop.
    fn passengers(
        &mut self,
        seconds: f64,
        here: bool,
        see: &Observation<'_>,
        loading_time: f64,
    ) -> Step {
        if !here {
            // Pulling away once arrived fails the stop, before or while loading.
            return if self.stage == Stage::Approaching {
                Step::Wait
            } else {
                Step::Fail
            };
        }
        if self.stage == Stage::Approaching {
            self.stage = Stage::Arrived;
        }
        if self.stage == Stage::Arrived && see.stopped {
            self.stage = Stage::Stopped;
        }
        // A train with no door controls cannot open any, so it loads as soon as it stops.
        if self.stage == Stage::Stopped && see.doors_open != Some(false) {
            self.stage = Stage::Loading;
            self.waited = 0.0;
        }
        if self.stage != Stage::Loading {
            return Step::Wait;
        }
        self.waited += seconds;
        if self.waited >= loading_time && see.doors_open != Some(true) {
            Step::Done
        } else {
            Step::Wait
        }
    }

    /// Moves on to the next target, or the next instruction; what that raises.
    fn finish(&mut self, succeeded: bool) -> Vec<Outcome> {
        let Some(instruction) = self.instructions.get(self.current) else {
            return Vec::new();
        };
        self.waited = 0.0;
        self.settled.clear();
        self.stage = Stage::Approaching;
        if let Some(results) = self.results.get_mut(self.current) {
            // ASSUMPTION(Q107): what a failed instruction had left to do fails with it.
            let over = if succeeded { 1 } else { results.len() };
            for result in results.iter_mut().skip(self.target).take(over) {
                *result = Some(succeeded);
            }
        }
        self.target += 1;
        if succeeded && self.target < instruction.targets.len() {
            return Vec::new();
        }
        self.target = 0;
        self.current += 1;
        let (text, event) = if succeeded {
            (&instruction.success_text, &instruction.success_event)
        } else {
            (&instruction.failure_text, &instruction.failure_event)
        };
        let mut outcomes = Vec::new();
        if !text.any().is_empty() {
            outcomes.push(Outcome::Message(text.clone()));
        }
        if !event.is_empty() {
            outcomes.push(Outcome::Event(event.clone()));
        }
        outcomes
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
        let left = self.instructions.iter().enumerate().skip(self.current);
        left.map(|(index, instruction)| {
            let at = if index == self.current {
                self.target
            } else {
                0
            };
            (index, at, instruction.targets.len())
        })
        .find_map(|(index, at, count)| (at < count).then_some((index, at)))
    }

    /// Whether this target is still to do.
    pub fn is_pending(&self, (instruction, target): (usize, usize)) -> bool {
        let results = self.results.get(instruction);
        results.and_then(|results| results.get(target)) == Some(&None)
    }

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
                    Some(key) if loading => format!("Close the doors ({key})"),
                    Some(key) => format!("Stop and open the doors ({key})"),
                    None => "Stop to load passengers".to_owned(),
                };
                ("Call at", Some(doing))
            }
            InstructionKind::PickUpFuelOrFreight => ("Load at", None),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loading_takes_the_duration_only_over_35_seconds() {
        let stop = target("platform", false);
        let table = |duration| {
            let mut stop = stop.clone();
            stop.duration = duration;
            Timetable::new(
                &[instruction(
                    InstructionKind::PickUpPassengers,
                    "",
                    vec![stop],
                )],
                HashMap::new(),
            )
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
            waypoint,
            operation: "Default".into(),
            ..Target::default()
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
            in_order: true,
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
                coupled: &|_, _| Progress::NotYet,
            },
        )
    }

    #[test]
    fn runs_in_order() {
        let event = |name: &str| vec![Outcome::Event(name.into())];
        let mut t = Timetable::new(
            &[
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
            ],
            HashMap::new(),
        );
        assert_eq!(t.objective(None).unwrap().place, "A");
        assert_eq!(see(&mut t, false, "", None), event("go"));
        assert!(see(&mut t, false, "B", None).is_empty());
        assert_eq!(see(&mut t, false, "A", None), event("passed"));
        let results: Vec<_> = t.progress().map(|(_, results)| results.to_vec()).collect();
        assert_eq!(results, [vec![], vec![Some(true)], vec![None]]);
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

    fn stop(duration: i32) -> Timetable {
        let mut platform = target("B", false);
        platform.duration = duration;
        let mut last = instruction(InstructionKind::PickUpPassengers, "end", vec![platform]);
        last.failure_event = "failed".into();
        Timetable::new(&[last], HashMap::from([("B".to_owned(), 50)]))
    }

    #[test]
    fn the_marker_wait_time_is_used_when_duration_is_not_over_35() {
        assert_eq!(stop(0).loading_time(), 50.0);
        assert_eq!(stop(20).loading_time(), 50.0);
        assert_eq!(stop(90).loading_time(), 90.0);
    }

    /// Runs a second and a half with these targets as asked.
    fn couple(t: &mut Timetable, done: &[&str]) -> Vec<Outcome> {
        let coupled = |target: &Target, _: &[&Target]| {
            if done.contains(&target.entity.as_str()) {
                Progress::Done
            } else {
                Progress::NotYet
            }
        };
        let see = Observation {
            stopped: true,
            on: &|_| true,
            doors_open: None,
            coupled: &coupled,
        };
        let mut outcomes = t.update(0.75, &see);
        outcomes.extend(t.update(0.75, &see));
        outcomes
    }

    #[test]
    fn coupling_jobs_need_the_vehicles_where_they_belong() {
        let targets = vec![target("A", false), target("B", false)];
        let mut job = instruction(InstructionKind::ConsistOperations, "end", targets);
        let mut t = Timetable::new(std::slice::from_ref(&job), HashMap::new());
        // Standing there is not enough, and B has to wait for A.
        assert!(couple(&mut t, &[]).is_empty());
        assert!(couple(&mut t, &["B"]).is_empty());
        assert!(t.is_pending((0, 1)));
        assert!(couple(&mut t, &["A"]).is_empty());
        assert!(!t.is_pending((0, 0)));
        assert_eq!(couple(&mut t, &["B"]), vec![Outcome::Event("end".into())]);
        // In any order.
        job.in_order = false;
        let mut t = Timetable::new(&[job], HashMap::new());
        assert!(couple(&mut t, &["B"]).is_empty());
        assert!(!t.is_pending((0, 1)));
        assert_eq!(t.next(), Some((0, 0)));
        assert_eq!(couple(&mut t, &["A"]), vec![Outcome::Event("end".into())]);
        assert_eq!(t.next(), None);
    }

    #[test]
    fn vehicles_have_to_stay_a_second() {
        let targets = vec![target("A", false)];
        let job = instruction(InstructionKind::ConsistOperations, "end", targets);
        let mut t = Timetable::new(&[job], HashMap::new());
        for progress in [Progress::Done, Progress::Reached, Progress::Done] {
            let see = Observation {
                stopped: true,
                on: &|_| false,
                doors_open: None,
                coupled: &|_, _| progress,
            };
            assert!(t.update(0.9, &see).is_empty());
            assert_eq!(t.current().unwrap().2, Stage::Stopped);
        }
    }

    #[test]
    fn loading_starts_when_a_door_opens() {
        let mut t = stop(0);
        // Standing with the doors shut for a long time does not load.
        for _ in 0..20 {
            assert!(see(&mut t, true, "B", Some(false)).is_empty());
        }
        // 50 seconds from the door opening, then it ends once they are shut.
        for _ in 0..10 {
            assert!(see(&mut t, true, "B", Some(true)).is_empty());
        }
        assert_eq!(
            see(&mut t, true, "B", Some(false)),
            vec![Outcome::Event("end".into())]
        );
    }

    #[test]
    fn only_a_timed_stop_is_due() {
        let mut timed = target("A", true);
        (timed.timetabled, timed.due, timed.duration) = (true, 300.0, 60);
        let mut plain = target("B", true);
        plain.due = 300.0;
        let stops = instruction(InstructionKind::StopAt, "", vec![timed, plain]);
        let t = Timetable::new(&[stops], HashMap::new());
        assert_eq!(t.objective_at((0, 0), None).unwrap().due, Some(240.0));
        assert_eq!(t.objective_at((0, 1), None).unwrap().due, None);
    }

    #[test]
    fn any_target_can_be_asked_about() {
        let mut t = Timetable::new(
            &[
                instruction(InstructionKind::StopAt, "", vec![target("A", true)]),
                instruction(InstructionKind::StopAt, "", vec![target("B", false)]),
            ],
            HashMap::new(),
        );
        assert_eq!(t.next(), Some((0, 0)));
        assert_eq!(t.objective_at((1, 0), None).unwrap().place, "B");
        see(&mut t, false, "A", None);
        assert_eq!(t.next(), Some((1, 0)));
        assert!(!t.is_pending((0, 0)));
        assert!(t.is_pending((1, 0)));
        assert!(!t.is_pending((7, 0)));
        // At the marker and still moving.
        see(&mut t, false, "B", None);
        assert_eq!(t.current().unwrap().2, Stage::Arrived);
    }

    #[test]
    fn open_doors_hold_the_stop() {
        let mut t = stop(0);
        for _ in 0..30 {
            assert!(see(&mut t, true, "B", Some(true)).is_empty());
        }
    }

    #[test]
    fn pulling_away_fails_the_stop() {
        let mut t = stop(0);
        assert!(see(&mut t, true, "B", Some(true)).is_empty());
        assert_eq!(
            see(&mut t, false, "", Some(true)),
            vec![Outcome::Event("failed".into())]
        );
        assert_eq!(t.objective(None), None);
        assert_eq!(t.progress().next().unwrap().1, [Some(false)]);
        // Before arriving, being elsewhere is no failure.
        let mut t = stop(0);
        assert!(see(&mut t, false, "", None).is_empty());
        assert!(t.objective(None).is_some());
    }

    #[test]
    fn a_train_with_no_doors_loads_once_it_stops() {
        let mut t = stop(0);
        for _ in 0..9 {
            assert!(see(&mut t, true, "B", None).is_empty());
        }
        assert_eq!(
            see(&mut t, true, "B", None),
            vec![Outcome::Event("end".into())]
        );
    }
}

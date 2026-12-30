//! The kinds of stop: standing or passing, passengers, and freight (spec: `scenarios.md`).
//!
//! Each goes through the game's states: arrived (a part of the train on the marker), stopped,
//! loading (or standing for the time the stop takes), then done or failed. Leaving the marker
//! before that is a missed stop, or one left early.

use super::*;
use crate::career::is_late;

/// Seconds loading takes at least.
const LOADING: f64 = 35.0;

/// Seconds a stop without passengers takes.
const STANDING_TIME: f64 = 20.0;

/// Seconds after which the last stop of all is done if it is early.
const LAST_STOP: f64 = 60.0;

const MPH: f32 = 2.236_936;

impl Timetable {
    /// Seconds loading at the current target is due to take, for telling when to arrive.
    pub(super) fn loading_time(&self) -> f64 {
        let instruction = self.instructions.get(self.current);
        let target = instruction.and_then(|i| i.targets.get(self.target));
        target.map_or(LOADING, |target| {
            dispatcher::loading_time(target, self.marker(target).wait)
        })
    }

    /// Seconds loading takes if it begins now, where the timetable says so. Elsewhere it is up to
    /// the platform (spec: `passengers.md`, rule 20).
    pub fn boarding_time(&self, now: f64) -> Option<f64> {
        /// Seconds before the train is due out at which the doors shut.
        const EARLY: f64 = 5.0;
        let target = self
            .instructions
            .get(self.current)?
            .targets
            .get(self.target)?;
        let left = f64::from(target.due) - now - EARLY;
        target.timetabled.then(|| left.max(BOARDING))
    }

    pub fn marker(&self, target: &Target) -> Marker {
        let marker = self.setting.markers.get(&target.entity);
        marker.copied().unwrap_or_default()
    }

    /// Seconds a stop without passengers is due to take, for telling when to arrive.
    pub(super) fn standing_time(&self, target: &Target) -> f64 {
        let marker = self.marker(target);
        dispatcher::standing_time(target, marker.wait, marker.plain_length)
    }

    /// Follows the train onto the marker and off it. `Some` if it left too soon.
    fn come_and_go(&mut self, here: bool, see: &Observation<'_>, target: &Target) -> Option<Step> {
        if here {
            if self.stage == Stage::Approaching {
                self.stage = Stage::Arrived;
            }
            return None;
        }
        let place = target.name.clone();
        match self.stage {
            Stage::Approaching => Some(Step::Wait),
            Stage::Arrived | Stage::Stopped => Some(Step::Fail(Some(Task::MissedStop { place }))),
            Stage::Loading if see.speed > STANDING => {
                Some(Step::Fail(Some(Task::LeftEarly { place })))
            }
            Stage::Loading => None,
        }
    }

    /// One tick at a place to stand at, or to pass.
    pub(super) fn stop_at(
        &mut self,
        here: bool,
        see: &Observation<'_>,
        target: &Target,
        condition: &dyn Fn() -> i32,
        outcomes: &mut Vec<Outcome>,
    ) -> Step {
        // The player need not go through waypoints.
        if target.waypoint {
            return Step::Done;
        }
        if let Some(step) = self.come_and_go(here, see, target) {
            return step;
        }
        let passing = target.min_speed != 0;
        if self.stage == Stage::Arrived && (passing || see.speed < STANDING) {
            self.stage = Stage::Stopped;
            self.stood = see.now;
        }
        let fast_enough = match target.min_speed {
            0 => true,
            1 => see.speed > STANDING,
            least => see.speed * MPH > least as f32,
        };
        if self.stage == Stage::Stopped && fast_enough {
            match condition() {
                0 => {}
                1 => {
                    self.stage = Stage::Loading;
                    self.ticked = see.now;
                }
                _ => return Step::Fail(None),
            }
        }
        if self.stage != Stage::Loading {
            return Step::Wait;
        }
        if !passing {
            if see.speed > STANDING {
                let place = target.name.clone();
                return Step::Fail(Some(Task::LeftEarly { place }));
            }
            if see.now - self.stood < STANDING_TIME {
                return Step::Wait;
            }
        }
        let due = f64::from(target.due);
        let times = target
            .timetabled
            .then(|| (self.ticked, due - self.standing_time(target)));
        self.score(see, target, times, None, outcomes);
        if !passing && target.timetabled && is_late(self.stood, due) && !self.setting.career {
            Step::Fail(None)
        } else {
            Step::Done
        }
    }

    /// One tick of a passenger stop.
    pub(super) fn passengers(
        &mut self,
        seconds: f64,
        here: bool,
        see: &Observation<'_>,
        target: &Target,
        condition: &dyn Fn() -> i32,
        outcomes: &mut Vec<Outcome>,
    ) -> Step {
        if let Some(step) = self.come_and_go(here, see, target) {
            return step;
        }
        if self.stage == Stage::Arrived && see.speed < STANDING {
            self.stage = Stage::Stopped;
            self.stood = see.now;
        }
        // A train with no door controls cannot open any, so it loads as soon as it stops.
        if self.stage == Stage::Stopped && see.doors_open != Some(false) {
            self.stage = Stage::Loading;
            self.waited = 0.0;
            self.ticked = see.now;
        }
        if self.stage != Stage::Loading {
            return Step::Wait;
        }
        let timed = self.boarding_time(self.ticked);
        self.loads_for = timed.or(see.platform_time).unwrap_or(BOARDING);
        let was_loading = self.waited < self.loads_for;
        // The time only runs once everyone who gets off is out (spec: `passengers.md`, rule 20).
        if !see.emptying {
            self.waited += seconds;
        }
        let loading = self.waited < self.loads_for;
        let loading_time = self.loading_time();
        if was_loading && !loading {
            outcomes.push(Outcome::ShutDoors);
        }
        let condition = condition();
        if condition == 0 {
            return Step::Wait;
        }
        let due = f64::from(target.due);
        let last_and_early = self.target + 1 == self.results[self.current].len()
            && self.is_final_stop()
            && due - loading_time > self.ticked
            && see.now - self.ticked > LAST_STOP;
        if loading && !last_and_early {
            return Step::Wait;
        }
        let times = target
            .timetabled
            .then_some((self.ticked, due - loading_time));
        self.score(see, target, times, Some(see.carriages), outcomes);
        let late = target.timetabled && self.ticked > due;
        if condition == 1 && (!late || self.setting.career) {
            Step::Done
        } else {
            Step::Fail(None)
        }
    }

    /// One tick at a place to load or unload freight or fuel. That has begun once a vehicle that
    /// was not served before is, and is over when none is any more.
    pub(super) fn freight(
        &mut self,
        here: bool,
        see: &Observation<'_>,
        target: &Target,
        condition: &dyn Fn() -> i32,
        outcomes: &mut Vec<Outcome>,
    ) -> Step {
        // Moving on once some is loaded is no failure, though a career scores it as leaving early.
        if !here && self.stage == Stage::Loading {
            let place = target.name.clone();
            outcomes.push(Outcome::Score(Task::LeftEarly { place }));
            return Step::Done;
        }
        if let Some(step) = self.come_and_go(here, see, target) {
            return step;
        }
        if self.stage == Stage::Arrived && see.speed < STANDING {
            self.stage = Stage::Stopped;
            self.stood = see.now;
        }
        let served = (see.transferring)(target.picking_up);
        let count = self.served.len();
        for vehicle in &served {
            if !self.served.contains(vehicle) {
                self.served.push(vehicle.clone());
            }
        }
        if self.stage == Stage::Stopped && self.served.len() > count {
            self.stage = Stage::Loading;
            self.ticked = see.now;
        }
        if self.stage != Stage::Loading || !served.is_empty() {
            return Step::Wait;
        }
        let condition = condition();
        if condition == 0 {
            return Step::Wait;
        }
        let due = f64::from(target.due);
        if target.timetabled {
            self.score(see, target, Some((self.ticked, due)), None, outcomes);
        }
        if condition == 1 && !(target.timetabled && is_late(self.ticked, due)) {
            Step::Done
        } else {
            Step::Fail(None)
        }
    }

    /// Tells the score of a stop that was made.
    fn score(
        &self,
        see: &Observation<'_>,
        target: &Target,
        times: Option<(f64, f64)>,
        carriages: Option<(u32, u32)>,
        outcomes: &mut Vec<Outcome>,
    ) {
        let accuracy = (see.accuracy)(&target.entity);
        if times.is_some() || accuracy.is_some() {
            outcomes.push(Outcome::Score(Task::Stop {
                place: target.name.clone(),
                times,
                carriages,
                accuracy,
            }));
        }
    }
}

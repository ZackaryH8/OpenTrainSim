//! The score of a career scenario: points for arriving on time and stopping in the right place,
//! and points lost for speeding, rough riding and the rest.
//!
//! Spec: `scenarios.md`, "Career score". [`Career`] is told what the train does; the driver's
//! tasks (`crate::timetable`) say how the stops went.

use std::borrow::Cow;

use saves::Archive;
use world::CareerRules;

/// The most a score can be.
const MOST: i32 = 1000;

/// Seconds after the start in which rough riding costs nothing.
const SETTLING: f64 = 5.0;

/// Speeds, m/s, under which the emergency brake costs nothing.
const STANDING: f32 = 0.1;

/// What a stop or another task did for the score.
#[derive(Debug, Clone, PartialEq)]
pub enum Task {
    /// Passengers were loaded, or the train stood where it was told to.
    Stop {
        place: String,
        /// Seconds after the start it was at the place, and was to be. `None` if it was not timed.
        times: Option<(f64, f64)>,
        /// The carriages that loaded, and all that could.
        carriages: Option<(u32, u32)>,
        /// Metres from the stopping point, at one.
        accuracy: Option<f32>,
    },
    /// Moved off before the job was done.
    LeftEarly { place: String },
    /// Went through without stopping.
    MissedStop { place: String },
}

/// Points, and what for.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Entry {
    pub points: i32,
    /// Such as "Left early".
    pub reason: Cow<'static, str>,
    /// Such as how late, or how fast.
    pub detail: String,
    pub place: String,
    /// Seconds after the start.
    pub at: f64,
}

/// What the train does now.
#[derive(Debug, Clone, Copy, Default)]
pub struct Riding {
    /// Metres per second.
    pub speed: f32,
    /// The speed and the limit in the driver's units, if the speed is above it.
    pub over: Option<(f32, f32)>,
    /// How hard the train pushes the driver to the side and along, g.
    pub lateral_g: f32,
    pub along_g: f32,
    pub emergency_brake: bool,
    pub wheel_slip: bool,
    /// Fuel units used since the last call.
    pub fuel: f32,
}

#[derive(Debug, Clone)]
pub struct Career {
    rules: CareerRules,
    entries: Vec<Entry>,
    total: i32,
    /// Nothing counts any more.
    finished: bool,
    last_second: f64,
    last_comfort: f64,
    last_speed_check: f64,
    /// The worst since the last check.
    lateral_g: f32,
    along_g: f32,
    over: Option<(f32, f32)>,
    was_over: bool,
    /// Seconds of speeding without a break.
    speeding: f32,
    fuel: f32,
    braking: bool,
    slipping: bool,
}

impl Career {
    pub fn new(rules: CareerRules) -> Self {
        Self {
            total: rules.start_score,
            rules,
            entries: Vec::new(),
            finished: false,
            last_second: 0.0,
            last_comfort: 0.0,
            last_speed_check: 0.0,
            lateral_g: 0.0,
            along_g: 0.0,
            over: None,
            was_over: false,
            speeding: 0.0,
            fuel: 0.0,
            braking: false,
            slipping: false,
        }
    }

    /// The score as it counts at the end.
    pub fn score(&self) -> i32 {
        self.total.clamp(0, MOST)
    }

    /// Every change of the score, oldest first.
    #[cfg(test)]
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// The medal the score is worth, if any.
    pub fn medal(&self) -> Option<&'static str> {
        let medals = [
            (self.rules.gold, "Gold"),
            (self.rules.silver, "Silver"),
            (self.rules.bronze, "Bronze"),
        ];
        let won = medals.into_iter().find(|&(least, _)| self.score() >= least);
        won.map(|(_, medal)| medal)
    }

    /// The score, and for a while what changed it last. `now` is seconds after the start.
    pub fn report(&self, now: f64) -> String {
        /// Seconds a change stays.
        const SHOWN: f64 = 6.0;
        let score = format!("Score {}", self.score());
        let last = self.entries.last().filter(|last| now - last.at < SHOWN);
        let Some(last) = last else { return score };
        let parts = [&*last.reason, &last.detail, &last.place];
        let parts: Vec<_> = parts.into_iter().filter(|part| !part.is_empty()).collect();
        format!("{score}  ·  {:+} {}", last.points, parts.join(", "))
    }

    /// The score, its medal and what cost points, most first: a line each.
    pub fn summary(&self) -> String {
        let medal = self.medal().map(|medal| format!(" ({medal})"));
        let mut lines = vec![format!(
            "Score: {}{}",
            self.score(),
            medal.unwrap_or_default()
        )];
        let mut lost: Vec<(&str, i32)> = Vec::new();
        for entry in self.entries.iter().filter(|entry| entry.points < 0) {
            match lost.iter_mut().find(|(reason, _)| **reason == entry.reason) {
                Some((_, points)) => *points += entry.points,
                None => lost.push((&*entry.reason, entry.points)),
            }
        }
        lost.sort_by_key(|&(_, points)| points);
        lines.extend(
            lost.iter()
                .map(|(reason, points)| format!("{reason}: {points}")),
        );
        lines.join("\n")
    }

    /// The scenario is over.
    pub fn finish(&mut self) {
        self.finished = true;
    }

    fn add(&mut self, at: f64, points: i32, reason: &'static str, detail: String, place: &str) {
        if self.finished {
            return;
        }
        self.total = (self.total + points).min(MOST);
        self.entries.push(Entry {
            points,
            reason: reason.into(),
            detail,
            place: place.to_owned(),
            at,
        });
    }

    /// Saves the score so far, or puts it back.
    pub fn keep(&mut self, archive: &mut Archive) {
        archive.list(
            "entries",
            &mut self.entries,
            Entry::default,
            |archive, entry| {
                archive.value("points", &mut entry.points);
                archive.value("reason", entry.reason.to_mut());
                archive.value("detail", &mut entry.detail);
                archive.value("place", &mut entry.place);
                archive.value("at", &mut entry.at);
            },
        );
        archive.value("total", &mut self.total);
        archive.value("finished", &mut self.finished);
        archive.value("last-second", &mut self.last_second);
        archive.value("last-comfort", &mut self.last_comfort);
        archive.value("last-speed-check", &mut self.last_speed_check);
        archive.value("lateral", &mut self.lateral_g);
        archive.value("along", &mut self.along_g);
        let mut over = self.over.map(|(speed, limit)| [speed, limit]);
        archive.value("over", &mut over);
        self.over = over.map(|[speed, limit]| (speed, limit));
        archive.value("was-over", &mut self.was_over);
        archive.value("speeding", &mut self.speeding);
        archive.value("fuel", &mut self.fuel);
        archive.value("braking", &mut self.braking);
        archive.value("slipping", &mut self.slipping);
    }

    /// The emergency brake button was pressed by the driver.
    pub fn emergency_button(&mut self, now: f64) {
        let points = -(self.rules.error_points as i32);
        self.add(now, points, "Emergency button press", String::new(), "");
    }

    /// A whistle board was passed in silence.
    pub fn whistle_ignored(&mut self, now: f64) {
        let points = -(self.rules.whistle_sign_points as i32);
        self.add(now, points, "Whistle sign ignored", String::new(), "");
    }

    /// How a task went.
    pub fn task(&mut self, now: f64, task: &Task) {
        let none = String::new;
        match task {
            Task::Stop {
                place,
                times,
                carriages,
                accuracy,
            } => {
                if let &Some((at, due)) = times {
                    self.arrival(now, at, due, place);
                    if let &Some((loaded, all)) = carriages {
                        self.carriages(now, loaded, all, place);
                    }
                }
                if let &Some(metres) = accuracy {
                    self.accuracy(now, metres, place);
                }
            }
            Task::LeftEarly { place } => {
                let points = -(self.rules.leave_early_points as i32);
                self.add(now, points, "Left early", none(), place);
            }
            Task::MissedStop { place } => {
                let points = -(self.rules.missed_stop_points as i32);
                self.add(now, points, "Missed stop", none(), place);
            }
        }
    }

    /// On time is up to the end of the minute it was due in.
    fn arrival(&mut self, now: f64, at: f64, due: f64, place: &str) {
        let all = self.rules.arrival_points as i32;
        if at <= 0.0 {
            return;
        }
        if !is_late(at, due) {
            self.add(now, all, "On time", String::new(), place);
            return;
        }
        let late = at as i32 - end_of_minute(due) as i32;
        let minutes = late / 60;
        let each = self.rules.late_points_per_second;
        let times = if minutes < 1 {
            1.0
        } else {
            minutes as f32 * self.rules.late_multiplier_per_minute
        };
        let points = all - (late as f32 * each * times) as i32;
        let detail = format!("{all} - {late}s late x {each:.1} x {times:.1}");
        self.add(now, points, "Late", detail, place);
    }

    /// Carriages that were not at the platform.
    fn carriages(&mut self, now: f64, loaded: u32, all: u32, place: &str) {
        // Rules of version 4 and older gave points for those that were, and only losses count.
        if self.rules.code_version <= 4 || loaded >= all {
            return;
        }
        let missed = all - loaded;
        let points = -((missed as f32 * self.rules.carriages_penalty) as i32);
        if points < 0 {
            let detail = missed.to_string();
            self.add(now, points, "Carriages not at the platform", detail, place);
        }
    }

    fn accuracy(&mut self, now: f64, metres: f32, place: &str) {
        let bonus = self.rules.accuracy_bonus;
        let off = (metres * self.rules.accuracy_penalty).min(self.rules.max_accuracy_penalty);
        let points = (bonus - off + 0.5).floor() as i32;
        if points != 0 {
            let detail = format!("{metres:.1} m");
            self.add(now, points, "Accuracy", detail, place);
        }
    }

    /// The train has gone on to `now`, seconds after the start.
    pub fn ride(&mut self, now: f64, riding: &Riding) {
        self.note(riding);
        if is_due(
            now,
            &mut self.last_comfort,
            self.rules.comfort_check_seconds,
        ) {
            self.comfort(now);
        }
        if is_due(now, &mut self.last_second, 1.0) {
            self.each_second(now, riding.speed);
        }
        if is_due(
            now,
            &mut self.last_speed_check,
            self.rules.speed_check_seconds,
        ) {
            self.speeding(now);
        }
    }

    /// Keeps the worst until the next check.
    fn note(&mut self, riding: &Riding) {
        let worst = |of: &mut f32, value: f32| {
            if value.abs() > of.abs() {
                *of = value;
            }
        };
        worst(&mut self.lateral_g, riding.lateral_g);
        worst(&mut self.along_g, riding.along_g);
        if let Some((speed, limit)) = riding.over {
            // A new spell of speeding starts at the single price again.
            if !self.was_over {
                self.speeding = 0.0;
                self.over = None;
            }
            let (most, highest) = self.over.unwrap_or_default();
            self.over = Some((speed.max(most), limit.max(highest)));
        }
        self.was_over = riding.over.is_some();
        self.braking = riding.emergency_brake;
        self.slipping = riding.wheel_slip;
        self.fuel += riding.fuel;
    }

    fn comfort(&mut self, now: f64) {
        let felt = [
            (
                std::mem::take(&mut self.lateral_g),
                self.rules.lateral_comfort_limit_g,
                "Sideways force",
            ),
            (
                std::mem::take(&mut self.along_g),
                self.rules.comfort_limit_g,
                "Force to the front or back",
            ),
        ];
        for (force, limit, reason) in felt {
            if force.abs() > limit && now >= SETTLING {
                let points = -((force.abs() * self.rules.points_per_g) as i32);
                self.add(now, points, reason, format!("{:.2} g", force.abs()), "");
            }
        }
    }

    fn each_second(&mut self, now: f64, speed: f32) {
        if self.braking && speed.abs() > STANDING {
            let points = -(self.rules.emergency_braking_points as i32);
            self.add(now, points, "Emergency brake", String::new(), "");
        }
        if self.slipping {
            let points = -(self.rules.wheel_slip_points as i32);
            self.add(now, points, "Wheel slip", String::new(), "");
        }
        let above = (self.fuel - self.rules.fuel_threshold).floor();
        if above >= 1.0 {
            self.fuel -= above;
            let points = -((above * self.rules.fuel_points) as i32);
            self.add(now, points, "Fuel use", String::new(), "");
        }
    }

    fn speeding(&mut self, now: f64) {
        let Some((speed, limit)) = self.over.take() else {
            return;
        };
        let every = self.rules.speed_check_seconds;
        self.speeding += every;
        let lost = ((speed - limit).ceil() * every) as i32;
        let times = self.speeding / self.rules.speed_multiplier_seconds;
        let times = ((times * self.rules.speed_multiplier) as i32).max(1);
        let detail = format!("{:.0} in a {limit:.0}", speed.ceil());
        self.add(now, -lost * times, "Speeding", detail, "");
    }
}

/// Whether it is time for a check made `every` so many seconds, counted from the start and not
/// from the last one.
fn is_due(now: f64, last: &mut f64, every: f32) -> bool {
    let every = f64::from(every);
    if now - *last < every {
        return false;
    }
    *last = if every > 0.0 { now - now % every } else { now };
    true
}

/// The end of the minute `due` is in, seconds. The game counts nothing before it as late.
pub fn end_of_minute(due: f64) -> f64 {
    ((due as i64 / 60 + 1) * 60) as f64
}

/// Whether something timed for `due` and done at `at` is late.
pub fn is_late(at: f64, due: f64) -> bool {
    at > end_of_minute(due)
}

#[cfg(test)]
mod tests;

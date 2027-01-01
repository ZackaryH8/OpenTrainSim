//! Where the player is to go next, as the HUD tells it: how far it is, when to be there and when the
//! train will be (spec: `hud.md`, "The destination panel").

use super::target::calls_from;
use super::*;
use crate::hud::Goal;
use dispatcher::{Dispatcher, Track};

/// Seconds in a day.
const DAY: f64 = 86_400.0;

impl RouteView {
    /// The target the player is told about, as the HUD shows it.
    pub(super) fn goal(&self) -> Option<Goal> {
        let (task, train) = (self.task.as_ref()?, self.train.as_ref()?);
        let marked = task.marked()?;
        let (kind, target) = task.timetable.target(marked)?;
        let start = self.scenario.as_ref().map_or(0.0, |of| of.start);
        let of_day = |since: f64| (start + since).rem_euclid(DAY) as u32;
        let made = task.timetable.stop_made(marked);
        // At the stop it is when the train came there, before that when it will.
        let arrival = match made {
            Some((stood, _)) => Some(stood),
            None => train.guide.arrival(calls_from(task, target)?),
        };
        let objective = task.timetable.objective_at(marked, None)?;
        Some(Goal {
            icon: self.icon_of(kind, target),
            via: target.waypoint || target.min_speed > 0,
            name: target.name.clone(),
            metres: train.way_left(task, target),
            due: objective.due.map(|due| of_day(f64::from(due))),
            eta: arrival.map(of_day),
            loaded: made.and_then(|(_, loaded)| loaded),
        })
    }
}

impl Train {
    /// Works out when the train gets to each of its calls if it is driven as the computer would.
    /// It is `now` seconds after the scenario's start.
    // ASSUMPTION(Q155): signals at danger and other trains are not counted, as in the game's path.
    pub(super) fn time_calls(&mut self, now: f64) {
        let traffic = &mut self.traffic;
        if traffic.dispatcher.is_empty() && traffic.dispatcher.track().lines.is_empty() {
            // Without other trains nothing has told it of the track yet.
            traffic.dispatcher = Dispatcher::new(Track {
                lines: self.guide.lines.clone(),
                signals: traffic.signals.clone(),
                speeds: traffic.speeds.clone(),
            });
        }
        let arrivals = self.journey().map_or_else(Vec::new, |journey| {
            let track = self.traffic.dispatcher.track();
            journey.arrivals(now, self.guide.ahead(), &self.graph, track)
        });
        self.guide.keep_arrivals(arrivals);
    }
}

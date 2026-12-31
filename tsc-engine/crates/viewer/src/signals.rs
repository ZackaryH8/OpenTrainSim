//! The route's signals and level crossings for the train on it: running them, keeping them told about the train
//! and the points, and passing what they say on.

use std::collections::HashMap;
use std::sync::Arc;

use assets::Library;
use script::{ScenarioRef, ScenarioState};
use signalling::{Beyond, Look, Output, Permission, Setups, Signalling, Train};
use world::{Guid, NearOrigin, TrackFollower, TrackGraph};

use crate::drive::{Drive, in_assets};
use crate::scenery::{Crowd, Loader};

/// How far the vehicles' scripts can ask about signals, metres.
const REACH: f32 = 10_000.0;

/// The most lines signal scripts may print in all.
const LOG_LIMIT: usize = 100;

/// Seconds points take to move over where the route gives no time of their own.
const POINTS_SECONDS: f32 = 3.0;

/// What the route map needs of a signal.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OnMap {
    pub state: i32,
    /// -1 if its script never gave one.
    pub pro_state: i32,
    /// 0 automatic, 1 controlled, 2 controlled with call on.
    pub mode: i32,
}

pub struct Signals {
    sim: Signalling,
    /// The signals by the ids of their objects.
    numbers: Arc<HashMap<Guid, usize>>,
    /// Per junction, the seconds its points take.
    motors: Vec<f32>,
    logged: usize,
    /// The speeds where the driven train is are in km/h, not mph.
    metric: bool,
    /// Signals whose lamps or arms changed and have not been drawn.
    changed: Vec<usize>,
    /// The level crossings, by number and object.
    crossings: Vec<(usize, Guid)>,
    /// Permission to pass a signal at danger was asked for going on from the rear.
    asked_rear: bool,
    /// It has run out, and the player is yet to be told.
    expired: bool,
}

impl Signals {
    /// Starts the signals with the trains where they are, the driven one first. `motors` are the junctions' own times.
    pub fn start(
        setups: Setups,
        graph: TrackGraph,
        motors: Vec<f32>,
        library: &Arc<Library>,
        scenario: Option<ScenarioRef>,
        trains: &[Train],
        metric: bool,
    ) -> Self {
        let reader = library.clone();
        let scenario: ScenarioRef =
            scenario.unwrap_or_else(|| ScenarioState::new().into_ref() as ScenarioRef);
        let mut sim = Signalling::new(graph, setups.junctions, scenario, move |path| {
            reader.read(&in_assets(path))?.ok()
        });
        sim.load(setups.signals);
        sim.start(trains);
        sim.settle();
        let crossings = sim.crossing_count();
        println!(
            "{} signals, {crossings} level crossings",
            sim.len() - crossings
        );
        let ids = sim.ids();
        // They are loaded after the signals.
        let mine = ids.iter().copied().enumerate();
        let crossing_ids = mine.skip(sim.len() - crossings).collect();
        let numbers = Arc::new(ids.into_iter().zip(0..).collect());
        let mut signals = Self {
            crossings: crossing_ids,
            sim,
            numbers,
            motors,
            logged: 0,
            metric,
            changed: Vec::new(),
            asked_rear: false,
            expired: false,
        };
        signals.collect();
        signals
    }

    pub fn set_metric(&mut self, metric: bool) {
        self.metric = metric;
    }

    /// A saved game goes on: the controlled signals are told their mode.
    pub fn resume(&mut self) {
        self.sim.resume();
        self.sim.settle();
        self.collect();
    }

    /// Points have been thrown.
    pub fn set_points(&mut self, junction: usize, state: u8) {
        let own = self.motors.get(junction).copied().unwrap_or(0.0);
        let seconds = if own > 0.0 { own } else { POINTS_SECONDS };
        self.sim.set_points(junction, state, seconds);
    }

    /// The driver asks to pass the signal ahead of `end` at danger, which is the `rear` or the
    /// front of the train. `may` answers for the trains beyond it.
    pub fn request_pass(
        &mut self,
        (end, rear): (TrackFollower, bool),
        may: impl FnOnce(&Beyond) -> bool,
    ) -> Option<Permission> {
        self.asked_rear = rear;
        self.expired = false;
        let answer = self.sim.request_pass(end, REACH, may);
        self.collect();
        answer
    }

    /// Whether the next signal going on from `front` within `reach` metres is at danger.
    pub fn is_at_danger(&mut self, front: TrackFollower, reach: f32) -> bool {
        self.sim.is_at_danger(front, reach) == Some(true)
    }

    /// Another train has moved. `number` is its own, from 1.
    pub fn pass_other(&mut self, number: usize, train: &Train) {
        self.sim.pass_train(number, train);
    }

    /// Whether a permission to pass a signal at danger has run out unused since the last call.
    pub fn take_expired(&mut self) -> bool {
        std::mem::take(&mut self.expired)
    }

    /// Trains are about to couple or part: this one leaves the signals it stands at.
    pub fn vacate(&mut self, number: usize, train: &Train) {
        self.sim.vacate(number, train);
    }

    /// This train has come of it.
    pub fn occupy(&mut self, number: usize, train: &Train) {
        self.sim.occupy(number, train);
    }

    /// A frame with the driven train here. `places` are what [`Drive::set_line`] was given for the
    /// whole train.
    pub fn frame(
        &mut self,
        seconds: f64,
        train: &Train,
        mut drive: Option<&mut Drive>,
        stretch: Option<(f32, f32)>,
    ) {
        self.sim.pass_train(0, train);
        self.sim.frame(seconds);
        for Output::Consist { message, argument } in self.sim.take_outputs() {
            if let Some(drive) = drive.as_mut() {
                drive.signal_message(message, &argument);
            }
        }
        let mut rear = train.front;
        rear.advance_preferring(&self.sim.graph(), -train.length, |id| {
            train.trail.contains(&id)
        });
        rear.turn_round();
        let end = if self.asked_rear { rear } else { train.front };
        self.expired |= self.sim.permission_expired(end, REACH);
        if let Some((drive, stretch)) = drive.zip(stretch) {
            let ahead = self.sim.restrictive_ahead(train.front, REACH);
            let behind = self.sim.restrictive_ahead(rear, REACH);
            let speeds = [train.front, rear].map(|end| self.route_speeds(end));
            drive.set_signals(&ahead, &behind, speeds, stretch);
        }
        self.collect();
    }

    /// The speeds of the routes set ahead of `from`: the distance to where each starts to hold,
    /// and metres per second, `f32::MAX` where one ends.
    fn route_speeds(&self, from: TrackFollower) -> Vec<(f32, f32)> {
        let unit = if self.metric { 1.0 / 3.6 } else { 0.447_04 };
        let speeds = self.sim.route_speeds(from, REACH).into_iter();
        speeds
            .map(|(distance, speed)| (distance, speed.map_or(f32::MAX, |v| v as f32 * unit)))
            .collect()
    }

    /// Whether this object is a level crossing that is run.
    pub fn is_crossing(&self, object: Guid) -> bool {
        self.crossings.iter().any(|&(_, id)| id == object)
    }

    /// Whether the script of the signal or crossing that is this object has switched off the
    /// part at `slots` (`ActivateEntity`).
    pub fn is_off(&self, object: Guid, slots: &[usize]) -> bool {
        self.numbers.get(&object).is_some_and(|&number| {
            let off = self.sim.look(number, |look| look.inactive.contains(slots));
            off == Some(true)
        })
    }

    /// What the script of the signal or crossing that is this object has done to its light at
    /// `slots`, if anything.
    pub fn light(&self, object: Guid, slots: &[usize]) -> Option<script::Light> {
        let &number = self.numbers.get(&object)?;
        self.sim
            .look(number, |look| look.lights.get(slots).cloned())?
    }

    pub fn set_night(&mut self, night: bool) {
        self.sim.set_night(night);
    }

    /// Gives `tell` the level crossings' objects and what their scripts have made of them.
    pub fn crossing_looks(&self, mut tell: impl FnMut(Guid, &Look)) {
        for &(number, object) in &self.crossings {
            self.sim.look(number, |look| tell(object, look));
        }
    }

    /// Where positions given to scripts are measured from.
    pub fn set_origin(&mut self, origin: NearOrigin) {
        self.sim.set_origin(origin);
    }

    fn collect(&mut self) {
        self.changed.extend(self.sim.take_changed());
        for line in self.sim.take_log() {
            if self.logged < LOG_LIMIT {
                self.logged += 1;
                eprintln!("{line}");
            }
        }
    }

    /// What the signal that is this object last gave the route map (basic and pro state), and
    /// its control mode. `None` for one the map does not show.
    pub fn on_map(&self, object: Guid) -> Option<OnMap> {
        let number = *self.numbers.get(&object)?;
        if !self.is_stopping(object) {
            return None;
        }
        let (state, pro_state, _) = self.sim.map_states(number)?;
        Some(OnMap {
            state,
            pro_state,
            mode: self.sim.control_mode(number)?,
        })
    }

    /// Whether trains stop at the signal that is this object. One without a blueprint counts as
    /// such, as in the game (`IsStoppingSignal` 0x180AE3860).
    pub fn is_stopping(&self, object: Guid) -> bool {
        let number = self.numbers.get(&object);
        number
            .and_then(|&number| self.sim.is_stopping(number))
            .unwrap_or(true)
    }

    /// The signals by the ids of their objects, for the scenery to know which to keep.
    pub fn objects(&self) -> &Arc<HashMap<Guid, usize>> {
        &self.numbers
    }

    /// Draws every signal in the crowd as it is now; after the crowd is made anew.
    pub fn dress_all(&mut self, crowd: &mut Crowd, loader: &Loader) {
        let here: Vec<Guid> = crowd.scripted().collect();
        for object in here {
            if let Some(&number) = self.numbers.get(&object) {
                self.sim
                    .look(number, |look| crowd.dress(object, look, loader));
            }
        }
        self.changed.clear();
    }

    /// Draws the signals that changed.
    pub fn dress_changed(&mut self, crowd: &mut Crowd, loader: &Loader) {
        if self.changed.is_empty() {
            return;
        }
        for number in std::mem::take(&mut self.changed) {
            let Some(object) = self.sim.id(number) else {
                continue;
            };
            self.sim
                .look(number, |look| crowd.dress(object, look, loader));
        }
    }
}

/// The front of a train as the signals are told of it.
pub fn train_at<'a>(
    front: TrackFollower,
    length: f32,
    trail: &'a [Guid],
    speed: f32,
    class: i32,
) -> Train<'a> {
    Train {
        front,
        length,
        trail,
        speed,
        class,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use signalling::Setup;

    #[test]
    fn only_signals_trains_stop_at_are_on_the_map() {
        let setup = |id, stopping| Setup {
            guid: Guid([id, 0]),
            stopping,
            control_mode: 1,
            ..Setup::default()
        };
        let setups = Setups {
            signals: vec![setup(1, true), setup(2, false)],
            junctions: Vec::new(),
            sounds: Vec::new(),
        };
        let graph = TrackGraph::new(&world::Network::default());
        let library = Arc::new(Library::new("no such folder"));
        let signals = Signals::start(setups, graph, Vec::new(), &library, None, &[], true);
        let [signal, board, unknown] = [1, 2, 3].map(|id| Guid([id, 0]));
        assert!(signals.is_stopping(signal));
        assert!(!signals.is_stopping(board));
        assert!(signals.is_stopping(unknown));
        assert_eq!(signals.on_map(signal).map(|on_map| on_map.mode), Some(1));
        assert_eq!(signals.on_map(board), None);
    }
}

//! The route's signals and level crossings for the train on it: running them, keeping them told about the train
//! and the points, and passing what they say on.

use std::collections::HashMap;
use std::sync::Arc;

use assets::Library;
use script::{ScenarioRef, ScenarioState};
use signalling::{Output, Setups, Signalling, Train};
use world::{Guid, TrackFollower, TrackGraph};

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
    pub current_mode: i32,
}

pub struct Signals {
    sim: Signalling,
    /// The signals by the ids of their objects.
    numbers: HashMap<Guid, usize>,
    /// Per junction, the seconds its points take.
    motors: Vec<f32>,
    logged: usize,
    /// Signals whose lamps or arms changed and have not been drawn.
    changed: Vec<usize>,
    /// The level crossings, by number and object.
    crossings: Vec<(usize, Guid)>,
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
    ) -> Self {
        let reader = library.clone();
        let scenario: ScenarioRef =
            scenario.unwrap_or_else(|| ScenarioState::new().into_ref() as ScenarioRef);
        let mut sim = Signalling::new(graph, setups.junctions, scenario, move |path| {
            reader.read(&in_assets(path))?.ok()
        });
        sim.load(setups.signals);
        sim.start(trains);
        let crossings = sim.crossing_count();
        println!(
            "{} signals, {crossings} level crossings",
            sim.len() - crossings
        );
        let ids = sim.ids();
        // They are loaded after the signals.
        let mine = ids.iter().copied().enumerate();
        let crossing_ids = mine.skip(sim.len() - crossings).collect();
        let numbers = ids.into_iter().zip(0..).collect();
        let mut signals = Self {
            crossings: crossing_ids,
            sim,
            numbers,
            motors,
            logged: 0,
            changed: Vec::new(),
        };
        signals.collect();
        signals
    }

    /// Points have been thrown.
    pub fn set_points(&mut self, junction: usize, state: u8) {
        let own = self.motors.get(junction).copied().unwrap_or(0.0);
        let seconds = if own > 0.0 { own } else { POINTS_SECONDS };
        self.sim.set_points(junction, state, seconds);
    }

    /// The driver asks to pass the signal ahead of `front` at danger.
    pub fn request_pass(&mut self, front: TrackFollower) -> Option<bool> {
        let answer = self.sim.request_pass(front, REACH);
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

    /// Trains are about to couple or part: this one leaves the signals it stands at.
    pub fn vacate(&mut self, number: usize, train: &Train) {
        self.sim.vacate(number, train);
    }

    /// This train has come of it.
    pub fn occupy(&mut self, train: &Train) {
        self.sim.occupy(train);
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
        if let Some((drive, stretch)) = drive.zip(stretch) {
            let ahead = self.sim.restrictive_ahead(train.front, REACH);
            let mut rear = train.front;
            rear.advance_preferring(&self.sim.graph(), -train.length, |id| {
                train.trail.contains(&id)
            });
            rear.turn_round();
            let behind = self.sim.restrictive_ahead(rear, REACH);
            drive.set_signals(&ahead, &behind, stretch);
        }
        self.collect();
    }

    /// Whether this object is a level crossing that is run.
    pub fn is_crossing(&self, object: Guid) -> bool {
        self.crossings.iter().any(|&(_, id)| id == object)
    }

    /// Gives `tell` what the level crossings have told their sounds, as (object, child, name,
    /// value).
    pub fn sound_parameters(&self, mut tell: impl FnMut(Guid, &str, &str, f32)) {
        for &(number, object) in &self.crossings {
            self.sim.look(number, |look| {
                for ((child, name), &value) in &look.sounds {
                    tell(object, child, name, value);
                }
            });
        }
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
    /// its control modes: its blueprint's and its own.
    pub fn on_map(&self, object: Guid) -> Option<OnMap> {
        let number = *self.numbers.get(&object)?;
        let (state, pro_state, _) = self.sim.map_states(number)?;
        let (mode, current_mode) = self.sim.control_modes(number)?;
        Some(OnMap {
            state,
            pro_state,
            mode,
            current_mode,
        })
    }

    /// What the signal that is this object shows a train: 0 clear, 1 warning, 2 stop.
    pub fn aspect(&self, object: Guid) -> Option<i32> {
        let number = *self.numbers.get(&object)?;
        Some(self.sim.map_states(number)?.0.max(0))
    }

    /// The signals by the ids of their objects, for the scenery to know which to keep.
    pub fn objects(&self) -> &HashMap<Guid, usize> {
        &self.numbers
    }

    /// Draws every signal in the crowd as it is now; after the crowd is made anew.
    pub fn dress_all(&mut self, crowd: &mut Crowd, loader: &Loader) {
        let here: Vec<Guid> = crowd.scripted().collect();
        for object in here {
            if let Some(&number) = self.numbers.get(&object) {
                self.sim.look(number, |look| {
                    crowd.dress(object, &look.nodes, &look.moved, &look.texts, loader)
                });
            }
        }
        self.changed.clear();
    }

    /// Draws the signals that changed.
    pub fn dress_changed(&mut self, crowd: &mut Crowd, loader: &Loader) {
        if self.changed.is_empty() {
            return;
        }
        let objects = self.sim.ids();
        for number in std::mem::take(&mut self.changed) {
            let Some(&object) = objects.get(number) else {
                continue;
            };
            self.sim.look(number, |look| {
                crowd.dress(object, &look.nodes, &look.moved, &look.texts, loader)
            });
        }
    }
}

/// The front of a train as the signals are told of it.
pub fn train_at<'a>(front: TrackFollower, length: f32, trail: &'a [Guid], speed: f32) -> Train<'a> {
    Train {
        front,
        length,
        trail,
        speed,
    }
}

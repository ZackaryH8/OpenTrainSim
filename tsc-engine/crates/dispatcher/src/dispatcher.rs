//! All the trains the computer drives, and which may go on to which track.
//!
//! Track is given out from signal to signal, each stretch to one train at a time. Where trains
//! meet on a single line, one is let in only as far as a place where it is in nobody's way.
//! (DIFFERENCES.md: the game books all its track ahead instead.) Who has points set for it
//! first is worked out ahead, in `rights`.

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};

use world::{Leg, Router, Stop, TrackFollower, TrackGraph, Traffic, points_along};

use crate::course::Course;
use crate::holds::Holds;
use crate::train::{Boarding, Motion, State, Train};
use crate::{Job, Performance, Service, Stretch};

pub use crate::course::Track;
pub use rights::Journey;
use rights::Rights;

mod rights;

/// Seconds between looks for a way, for a train that found none.
const RETRY: f64 = 30.0;
/// The most ways looked for at a time ahead of need, once the first have been: it takes some
/// milliseconds each.
const AT_ONCE: usize = 1;

/// Where a train on the route is.
#[derive(Debug, Clone, PartialEq)]
pub struct Seen {
    /// What it is known by. The player's is not among them.
    pub number: usize,
    /// Its front and its back, facing outwards.
    pub ends: [TrackFollower; 2],
    /// Metres.
    pub length: f32,
    /// The track under it, from its front.
    pub under: Vec<Stretch>,
    /// The running numbers of its vehicles.
    pub vehicles: Vec<String>,
}

/// The train the player drives.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Player {
    pub under: Vec<Stretch>,
    /// The track it will need next.
    pub ahead: Vec<Stretch>,
    /// All of the way it still has to go, as far as that is known.
    pub way: Vec<Leg>,
    /// How it goes along that.
    pub journey: Option<Journey>,
    /// Its way has yet to be looked for: no points are set ahead for others until then.
    pub undecided: bool,
    /// The running numbers of its vehicles.
    pub vehicles: Vec<String>,
}

/// How far a train has got with what it has to do.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Progress {
    /// The next of its calls.
    pub call: usize,
    pub state: State,
    /// It goes with its front ahead.
    pub front_leads: bool,
    /// m/s.
    pub speed: f32,
}

/// Runs the trains.
#[derive(Debug, Clone, Default)]
pub struct Dispatcher {
    track: Track,
    trains: HashMap<usize, Train>,
    /// Which trains go over each ribbon each way, and how far along their way that is.
    users: HashMap<Leg, Vec<(usize, usize)>>,
    rights: Rights,
    /// It has given out track before.
    begun: bool,
}

impl Dispatcher {
    pub fn new(track: Track) -> Self {
        Self {
            track,
            ..Self::default()
        }
    }

    /// Takes on the driving of a train.
    pub fn add(&mut self, number: usize, service: Service) {
        self.trains.insert(number, Train::new(service));
    }

    /// Gives a train a driver with nothing to do, if it has none.
    pub fn man(&mut self, number: usize) {
        self.trains.entry(number).or_insert_with(Train::idle);
    }

    /// A train is known by another number now, as when another takes it in.
    pub fn renumber(&mut self, from: usize, to: usize) {
        if let Some(train) = self.trains.remove(&from) {
            self.trains.insert(to, train);
            self.list_users();
        }
    }

    /// Whether any of the trains holds some of this track.
    pub(crate) fn holds_any(&self, wanted: &Holds) -> bool {
        self.trains
            .values()
            .any(|train| train.holds.clashes(wanted))
    }

    /// Gives up driving a train.
    pub fn remove(&mut self, number: usize) {
        if self.trains.remove(&number).is_some() {
            self.list_users();
        }
    }

    /// The job a train has come to do, once.
    pub fn take_job(&mut self, number: usize) -> Option<Job> {
        self.trains.get_mut(&number)?.job.take()
    }

    /// A train is made up of other vehicles now: it can do something else, and looks for a way
    /// for its new length when it leaves.
    pub fn remade(&mut self, number: usize, performance: Performance, electric: bool) {
        if let Some(train) = self.trains.get_mut(&number) {
            train.service.performance = performance;
            train.service.electric = electric;
            train.course = None;
            train.holds = Holds::default();
            self.list_users();
        }
    }

    /// The track the trains go over.
    pub fn track(&self) -> &Track {
        &self.track
    }

    pub fn is_empty(&self) -> bool {
        self.trains.is_empty()
    }

    /// What a train is doing, if it is one of these.
    pub fn state(&self, number: usize) -> Option<State> {
        Some(self.trains.get(&number)?.state)
    }

    /// Set while a train stands for people to get on and off.
    pub fn boarding(&self, number: usize) -> Option<Boarding> {
        self.trains.get(&number)?.boarding()
    }

    /// How far a train has got, to be put back by [`Self::restore`].
    pub fn progress(&self, number: usize) -> Option<Progress> {
        let train = self.trains.get(&number)?;
        Some(Progress {
            call: train.call,
            state: train.state,
            front_leads: train.front_leads,
            speed: train.speed,
        })
    }

    /// Puts back how far a train had got. It looks for its way again from where it is.
    pub fn restore(&mut self, number: usize, progress: Progress) {
        // One that was cut off an earlier train has a driver the scenario knows nothing of.
        self.man(number);
        if let Some(train) = self.trains.get_mut(&number) {
            train.call = progress.call;
            train.front_leads = progress.front_leads;
            train.speed = progress.speed;
            train.state = match progress.state {
                State::Running => State::Lost { retry: 0.0 },
                other => other,
            };
        }
    }

    /// Where the ways of the trains have yet to turn round, in no order.
    pub fn turns(&self) -> Vec<Leg> {
        let trains = self.trains.values();
        trains.flat_map(Train::turns_ahead).collect()
    }

    /// Whether the front of a train goes first.
    pub fn front_leads(&self, number: usize) -> bool {
        self.trains
            .get(&number)
            .is_none_or(|train| train.front_leads)
    }

    /// Whether one of the trains holds this place where lines meet, such as a set of points.
    pub fn holds(&self, place: usize) -> bool {
        let mut trains = self.trains.values();
        trains.any(|train| train.holds.meetings.contains(&place))
    }

    /// Moves a train on for the `seconds` up to `now`, seconds after the scenario's start.
    pub fn drive(
        &mut self,
        number: usize,
        now: f64,
        seconds: f64,
        ends: [TrackFollower; 2],
    ) -> Motion {
        let train = self.trains.get_mut(&number);
        train.map_or_else(Motion::default, |train| train.drive(now, seconds, ends))
    }

    /// Finds ways, lets trains set off and gives out track. To be done about once a second.
    /// Returns the points that have to be moved, with the states each may be in.
    pub fn plan(
        &mut self,
        now: f64,
        graph: &TrackGraph,
        seen: &[Seen],
        player: &Player,
    ) -> Vec<(usize, Vec<u8>)> {
        self.find_ways(now, graph, seen);
        self.renew_bookings(now, seen);
        let mut standing = vec![(None, Holds::under(graph, &player.under))];
        for place in seen {
            let under = Holds::under(graph, &place.under);
            let Some(train) = self.trains.get_mut(&place.number) else {
                standing.push((Some(place.number), under));
                continue;
            };
            train.holds = under;
            if train.state == State::Running {
                if train.locate(place.ends) {
                    train.claimed = train.claimed.max(train.at);
                    train.hold(train.at, train.claimed);
                } else {
                    train.lose_way(now);
                }
            }
        }
        self.settle(now, graph, player);
        let ahead = player.ahead_within(self.players_reach());
        standing.push((None, Holds::under(graph, &ahead)));
        let mut asking: Vec<_> = seen
            .iter()
            .filter_map(|place| Some((place, self.trains.get(&place.number)?)))
            .filter(|(_, train)| train.wants_more())
            .map(|(place, train)| (Reverse(priority(train.service.class)), place))
            .collect();
        asking.sort_by_key(|(priority, place)| (*priority, place.number));
        for (_, place) in asking {
            let joining = self.joining(place.number, seen, player);
            let end = self.offer(place, &joining, &standing, player);
            let Some(train) = self.trains.get_mut(&place.number) else {
                continue;
            };
            if let Some(end) = end {
                train.hold(train.claimed, end);
                train.claimed = end;
                train.held = None;
            } else if train.speed <= 0.0 {
                train.held.get_or_insert(now);
            }
        }
        let mut points = Vec::new();
        for place in seen {
            if let Some(train) = self.trains.get(&place.number) {
                points.extend(points_along(graph, &train.legs_held()));
            }
        }
        if !player.undecided {
            let held: HashSet<_> = points.iter().map(|(junction, _)| *junction).collect();
            let ahead = self.points_ahead(graph, &standing).into_iter();
            points.extend(
                ahead.filter(|(junction, _)| !held.contains(junction) && !self.holds(*junction)),
            );
        }
        points
    }

    /// Looks for the ways of trains that need one, and starts those whose time has come.
    fn find_ways(&mut self, now: f64, graph: &TrackGraph, seen: &[Seen]) {
        let mut found = false;
        let mut early = 0;
        for place in seen {
            let Some(train) = self.trains.get_mut(&place.number) else {
                continue;
            };
            let due = match train.state {
                State::Waiting => train.service.start <= now,
                State::Lost { retry } => retry <= now,
                _ => continue,
            };
            if train.state == State::Waiting {
                train.speed = train.service.start_speed;
            }
            if train.course.is_none() {
                // The others need to know of its way before it sets off.
                let enough = self.begun && early >= AT_ONCE;
                if !due && (enough || matches!(train.state, State::Lost { .. })) {
                    continue;
                }
                early += usize::from(!due);
                found |= train.find_way(graph, &self.track, place);
            }
            if !due {
                continue;
            }
            if train.calls_left().is_empty() {
                train.state = State::Finished;
            } else if train.course.is_none() {
                train.state = State::Lost { retry: now + RETRY };
            } else {
                train.state = State::Running;
            }
        }
        self.begun = true;
        if found {
            self.list_users();
        }
    }

    fn list_users(&mut self) {
        self.users.clear();
        for (&number, train) in &self.trains {
            let sections = train.course.iter().flat_map(|course| &course.sections);
            let spans = sections.flat_map(|section| &section.spans);
            for (order, span) in spans.enumerate() {
                let users = self.users.entry(span.leg).or_default();
                users.push((number, order));
            }
        }
    }

    /// The trains holding vehicles the next call of a train picks up: their numbers, `None` for
    /// the player's. Their track is no bar to it.
    fn joining(&self, number: usize, seen: &[Seen], player: &Player) -> Vec<Option<usize>> {
        let train = self.trains.get(&number);
        let call = train.and_then(|train| train.calls_left().first());
        let job = call.and_then(|call| call.job.as_ref());
        let Some(job) = job.filter(|job| !job.drop) else {
            return Vec::new();
        };
        let holds = |vehicles: &[String]| job.vehicles.iter().any(|one| vehicles.contains(one));
        let others = seen.iter().filter(|other| other.number != number);
        let theirs = others.filter(|other| holds(&other.vehicles));
        let mut found: Vec<_> = theirs.map(|other| Some(other.number)).collect();
        if holds(&player.vehicles) {
            found.push(None);
        }
        found
    }

    /// How far a train may go on, if it can have the track to the next place to wait at.
    /// The track of the trains it is `joining` is no bar to it.
    fn offer(
        &self,
        place: &Seen,
        joining: &[Option<usize>],
        standing: &[(Option<usize>, Holds)],
        player: &Player,
    ) -> Option<f32> {
        let train = self.trains.get(&place.number)?;
        let section = train.section()?;
        let goal = train.goal();
        let signals = section.signals.iter().copied();
        let ends = signals.filter(|&at| at > train.claimed + 1.0);
        let last = section.spans.last()?.end();
        let mut ends = ends.chain([last]);
        let waits_well = |&end: &f32| {
            let mut spans = section.spans_between(end - place.length, end);
            end >= goal
                || !spans.any(|at| self.is_opposed(place.number, section.spans[at].leg, player))
        };
        let end = ends.find(waits_well).unwrap_or(last);
        let wanted = Holds {
            stretches: section.stretches(train.claimed, end).collect(),
            meetings: section.meetings(train.claimed, end).collect(),
        };
        let skipped = |number: usize| number == place.number || joining.contains(&Some(number));
        let others = self.trains.iter().filter(|(number, _)| !skipped(**number));
        let standing = standing.iter().filter(|(number, _)| match *number {
            Some(number) => !skipped(number),
            None => !joining.contains(&None),
        });
        let mut held = others
            .map(|(_, train)| &train.holds)
            .chain(standing.map(|(_, holds)| holds));
        let barred = self.rights.refuses(place.number, &wanted);
        (!barred && !held.any(|held| held.clashes(&wanted))).then_some(end)
    }

    /// Whether another train still has to come over this ribbon the other way.
    fn is_opposed(&self, number: usize, leg: Leg, player: &Player) -> bool {
        let leg = leg.turned();
        let mut users = self.users.get(&leg).into_iter().flatten();
        player.way.contains(&leg)
            || users.any(|(user, order)| {
                let still = |train: &Train| {
                    train.course.is_some()
                        && train.state != State::Finished
                        && train.order() <= *order
                };
                *user != number && self.trains.get(user).is_some_and(still)
            })
    }
}

impl Train {
    /// Looks for the way from where it is to the calls left. True if there is one.
    fn find_way(&mut self, graph: &TrackGraph, track: &Track, place: &Seen) -> bool {
        let stops = self.calls_left().iter().map(|call| Stop {
            ribbons: call.stretches.iter().map(|part| part.0).collect(),
            reversing: call.reversing,
        });
        let stops: Vec<_> = stops.collect();
        let router = Router {
            graph,
            lines: &track.lines,
            traffic: Traffic::of(self.service.class),
            electric: self.service.electric,
            length: place.length,
        };
        let lead = place.ends[usize::from(!self.front_leads)];
        let (mut way, mut reached) = (Vec::new(), Vec::new());
        if self.speed > 0.0 {
            (way, reached) = router.way_by_stop(&[lead], &stops);
        }
        if reached.is_empty() {
            self.speed = 0.0;
            (way, reached) = router.way_by_stop(&place.ends, &stops);
        }
        let (Some(&first), false) = (way.first(), reached.is_empty()) else {
            return false;
        };
        let course = Course::new(
            &way,
            &reached,
            self.calls_left(),
            (graph, track),
            &self.service.performance,
            place.length,
        );
        self.send(course, first, place.ends);
        true
    }

    /// Keeps others off this part of its section.
    fn hold(&mut self, from: f32, to: f32) {
        let Some(section) = self.section() else {
            return;
        };
        let stretches: Vec<_> = section.stretches(from, to).collect();
        let meetings: Vec<_> = section.meetings(from, to).collect();
        self.holds.stretches.extend(stretches);
        self.holds.meetings.extend(meetings);
    }

    /// The ribbons from where it is to as far as it may go.
    fn legs_held(&self) -> Vec<Leg> {
        let Some(section) = self.section().filter(|_| self.state == State::Running) else {
            return Vec::new();
        };
        let spans = section.spans_between(self.at, self.claimed);
        spans.map(|at| section.spans[at].leg).collect()
    }
}

/// Who goes first, by `ServiceClass`: the higher.
fn priority(class: i32) -> i32 {
    match class {
        0 => 10,
        1 => 1,
        2 => 9,
        3 => 8,
        4 => 7,
        5 => 6,
        6 => 5,
        7 => 4,
        8 => 3,
        9 => 100,
        10 => 12,
        _ => 0,
    }
}

#[cfg(test)]
mod tests;

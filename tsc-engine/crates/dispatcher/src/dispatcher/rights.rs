//! Which train has the use of each place where lines meet first, the player's among them
//! (spec: `dispatcher.md`).
//!
//! The points along a train's way are set for it as soon as it is the next to use them, however
//! far off it still is. So a signal that leads over points another train comes to first is at
//! danger long before that train is near.

use std::collections::{HashMap, HashSet};

use world::{Leg, TrackGraph, points_along};

use super::{Dispatcher, Player, Seen, priority};
use crate::booking::Booking;
use crate::course::Course;
use crate::holds::Holds;
use crate::train::{State, Train};
use crate::{Call, Performance, Service, Stretch};

/// How often it is worked out again when a train gets where, seconds.
const RENEWED: f64 = 30.0;
/// Seconds a train may be kept waiting before the player's gets the points it was to have first.
/// It might be waiting for the player's in a way the bookings do not show.
const PATIENCE: f64 = 60.0;
/// Seconds a train may be kept waiting for the player's, for the same reason.
const PLAYERS_TIME: f64 = 300.0;
/// Seconds before it has to brake for a signal that a train has the track behind it for good.
const EARLY: f64 = 4.0;

/// How the player's train is to go on.
#[derive(Debug, Clone, PartialEq)]
pub struct Journey {
    /// The calls left that can be reached.
    pub calls: Vec<Call>,
    /// How many legs of the way lead to each.
    pub reached: Vec<usize>,
    /// Its front and its back, facing outwards.
    pub ends: [world::TrackFollower; 2],
    /// Metres.
    pub length: f32,
    /// m/s, the way it goes.
    pub speed: f32,
    /// The driver's `ServiceClass`.
    pub class: i32,
    pub performance: Performance,
}

/// Who has what first.
#[derive(Debug, Clone, Default)]
pub(super) struct Rights {
    /// The train that uses each place next, where it is one of the computer's.
    first: HashMap<usize, usize>,
    /// The places the player's train is too near to for another to get them.
    let_in: HashSet<usize>,
    /// What trains may not have before the player.
    refused: HashSet<(usize, usize)>,
    /// How far ahead the player's train may count on the track, metres.
    reach: Option<f32>,
}

/// A stretch of the player's way another train needs too.
struct Conflict {
    number: usize,
    /// The first and last of the player's bookings on it.
    span: (usize, usize),
    from: f64,
    until: f64,
    /// The other train holds some of it, or track on the player's way there.
    inside: bool,
    /// The player's train is in the way of the other one.
    blocked: bool,
}

impl Rights {
    pub fn refuses(&self, number: usize, wanted: &Holds) -> bool {
        let mut meetings = wanted.meetings.iter();
        meetings.any(|&meeting| self.refused.contains(&(number, meeting)))
    }

    pub fn has(&self, number: usize, meeting: usize) -> bool {
        self.first.get(&meeting) == Some(&number)
    }
}

impl Dispatcher {
    /// Whether the points here are for one of these trains to have set, not for the player's.
    pub fn goes_first(&self, junction: usize) -> bool {
        let first = self.rights.first.get(&junction);
        first.is_some_and(|number| self.trains.contains_key(number)) || self.holds(junction)
    }

    /// Works out again when some of the trains get where.
    pub(super) fn renew_bookings(&mut self, now: f64, seen: &[Seen]) {
        for place in seen {
            if let Some(train) = self.trains.get_mut(&place.number)
                && train.is_bound()
                && train.booked.is_none_or(|booked| now - booked >= RENEWED)
            {
                // Not all of them at the same time from then on.
                let apart = (place.number % RENEWED as usize) as f64;
                train.booked = Some(train.booked.map_or(now - apart, |_| now));
                train.bookings = train.book(now, place.length);
            }
        }
    }

    /// Decides who goes first everywhere. The holds of the trains are up to date.
    pub(super) fn settle(&mut self, now: f64, graph: &TrackGraph, player: &Player) {
        let mut best: HashMap<usize, (usize, Booking)> = HashMap::new();
        let mut numbers: Vec<_> = self.trains.keys().copied().collect();
        numbers.sort_unstable();
        for number in numbers {
            let train = &self.trains[&number];
            for booking in train.live() {
                let better = best.get(&booking.meeting).is_none_or(|(other, theirs)| {
                    *other != number && train.beats(booking, &self.trains[other], theirs)
                });
                if better {
                    best.insert(booking.meeting, (number, *booking));
                }
            }
        }
        let first = best
            .into_iter()
            .map(|(meeting, (number, _))| (meeting, number));
        let mut rights = Rights {
            first: first.collect(),
            ..Rights::default()
        };
        self.place_player(now, graph, player, &mut rights);
        self.rights = rights;
    }

    /// Finds what the player's train has before the others.
    fn place_player(&self, now: f64, graph: &TrackGraph, player: &Player, rights: &mut Rights) {
        let journey = player.journey.as_ref();
        let Some((journey, train)) =
            journey.and_then(|own| Some((own, own.train(now, &player.way, graph, &self.track)?)))
        else {
            return;
        };
        let bookings = train.book(now, journey.length);
        let under = Holds::under(graph, &player.under).meetings;
        let mut theirs = HashSet::new();
        let mut late = 0.0;
        let own = priority(train.service.class);
        for conflict in self.conflicts(player, &bookings) {
            let of = &bookings[conflict.span.0..=conflict.span.1];
            let from = of[0].from + late;
            let until = of.iter().map(|b| b.until).fold(0.0, f64::max) + late;
            let other = &self.trains[&conflict.number];
            let let_in = of.iter().any(|booking| {
                under.contains(&booking.meeting) || self.rights.let_in.contains(&booking.meeting)
            });
            let waited = other.held.map_or(0.0, |since| now - since);
            let apart = conflict.until <= from || until <= conflict.from;
            let wins = own > priority(other.service.class);
            let other_first = if conflict.inside {
                true
            } else if let_in || conflict.blocked || waited > PATIENCE {
                false
            } else if apart || conflict.until.is_infinite() {
                conflict.from < from
            } else {
                !wins
            };
            if other_first {
                theirs.extend(conflict.span.0..=conflict.span.1);
                if conflict.until.is_finite() {
                    late += (conflict.until - from).max(0.0);
                }
            } else if waited <= PLAYERS_TIME && (let_in || wins && !apart) {
                let refused = of.iter().map(|b| (conflict.number, b.meeting));
                rights.refused.extend(refused);
            }
        }
        for (index, booking) in bookings.iter().enumerate() {
            if theirs.contains(&index) {
                if booking.section == 0 {
                    let left = (booking.signal - train.at).max(0.0);
                    rights.reach = Some(rights.reach.map_or(left, |reach| reach.min(left)));
                }
                continue;
            }
            // Only the first time it gets there counts.
            let again = bookings[..index].iter();
            if !again.map(|b| b.meeting).any(|m| m == booking.meeting) {
                rights.first.remove(&booking.meeting);
            }
            let near = train.speed > 0.0 && booking.from <= now + EARLY;
            if near || self.rights.let_in.contains(&booking.meeting) {
                rights.let_in.insert(booking.meeting);
            }
        }
    }

    /// Where other trains need what the player's does, by how far along its way that is.
    fn conflicts(&self, player: &Player, bookings: &[Booking]) -> Vec<Conflict> {
        // The parts of the player's way trains come over the other way, and what blocks them.
        let mut opposed: HashSet<(usize, usize)> = HashSet::new();
        for (index, leg) in player.way.iter().enumerate() {
            let users = self.users.get(&leg.turned()).into_iter().flatten();
            let coming = users.filter(|(user, order)| self.trains[user].order() <= *order);
            opposed.extend(coming.map(|&(user, _)| (user, index)));
        }
        let mut conflicts = Vec::new();
        for (&number, train) in &self.trains {
            let mut found: Option<Conflict> = None;
            for (index, own) in bookings.iter().enumerate() {
                let Some(theirs) = train.live().find(|b| b.meeting == own.meeting) else {
                    continue;
                };
                let inside = train.holds.meetings.contains(&own.meeting)
                    || self.is_before(number, player, own.order);
                let blocked = self.is_behind(number, &player.under, theirs.order);
                if let Some(before) = &mut found {
                    let legs = bookings[before.span.1].order..own.order;
                    // On a single line the two cannot pass: it is won or lost as one.
                    if legs.into_iter().all(|leg| opposed.contains(&(number, leg))) {
                        before.span.1 = index;
                        before.from = before.from.min(theirs.from);
                        before.until = before.until.max(theirs.until);
                        before.inside |= inside;
                        before.blocked |= blocked;
                        continue;
                    }
                }
                conflicts.extend(found.replace(Conflict {
                    number,
                    span: (index, index),
                    from: theirs.from,
                    until: theirs.until,
                    inside,
                    blocked,
                }));
            }
            conflicts.extend(found);
        }
        conflicts.sort_by_key(|conflict| (conflict.span.0, conflict.number));
        conflicts
    }

    /// Whether a train is on the player's way ahead, before its ribbon `order`.
    fn is_before(&self, number: usize, player: &Player, order: usize) -> bool {
        let lead = player.journey.as_ref().map(|journey| journey.ends);
        let legs = player.way.iter().take(order).enumerate();
        let mut on = legs.flat_map(|(index, leg)| {
            let theirs = self.trains[&number].holds.stretches.iter();
            theirs
                .filter(|part| part.0 == leg.ribbon)
                .map(move |part| (index, *leg, *part))
        });
        on.any(|(index, leg, (_, from, to))| {
            // On the ribbon the player's train is on, only in front of that.
            let mut ends = lead.iter().flatten().filter(|end| Leg::from(**end) == leg);
            index > 0
                || ends.any(|end| {
                    if leg.forward {
                        from >= end.at
                    } else {
                        to <= end.at
                    }
                })
        })
    }

    /// Whether a train has to go over this track before it is `order` ribbons along its way.
    pub(super) fn is_behind(&self, number: usize, under: &[Stretch], order: usize) -> bool {
        let train = &self.trains[&number];
        under.iter().any(|&(ribbon, from, to)| {
            [true, false].into_iter().any(|forward| {
                let users = self.users.get(&Leg { ribbon, forward });
                let mut passes = users.into_iter().flatten();
                passes.any(|&(user, at)| {
                    let ahead = || {
                        let span = train.section().and_then(|of| of.spans.get(train.span));
                        span.is_some_and(|span| span.along(from).max(span.along(to)) > train.at)
                    };
                    let here = train.order();
                    user == number && at < order && (at > here || at == here && ahead())
                })
            })
        })
    }

    /// The points set for trains ahead of their coming, where they are the next to use them.
    /// Those of `standing` stay as they are.
    pub(super) fn points_ahead(
        &self,
        graph: &TrackGraph,
        standing: &[(Option<usize>, Holds)],
    ) -> Vec<(usize, Vec<u8>)> {
        let mut points = Vec::new();
        for (&number, train) in &self.trains {
            if !train.is_bound() {
                continue;
            }
            let free = |junction: usize| {
                let mut standing = standing.iter();
                self.rights.has(number, junction)
                    && !standing.any(|(_, holds)| holds.meetings.contains(&junction))
            };
            let found = points_along(graph, &train.legs_left());
            points.extend(found.into_iter().filter(|(junction, _)| free(*junction)));
        }
        points
    }

    /// How far ahead the player's train may count on the track, if something ends that.
    pub(super) fn players_reach(&self) -> Option<f32> {
        self.rights.reach
    }
}

impl Journey {
    /// The player's train as if the computer drove it along `way`.
    fn train(
        &self,
        now: f64,
        way: &[Leg],
        graph: &TrackGraph,
        track: &super::Track,
    ) -> Option<Train> {
        let first = *way.first()?;
        let course = Course::new(
            way,
            &self.reached,
            &self.calls,
            (graph, track),
            &self.performance,
            self.length,
        );
        let mut train = Train::new(Service {
            calls: self.calls.clone(),
            start: now,
            start_speed: self.speed,
            class: self.class,
            electric: false,
            performance: self.performance,
        });
        train.send(course, first, self.ends);
        if !train.locate(self.ends) {
            return None;
        }
        train.speed = self.speed;
        train.state = State::Running;
        Some(train)
    }

    /// When the train gets to each of its calls if it goes as the computer would drive it and
    /// nothing holds it up, seconds after the scenario's start.
    pub fn arrivals(
        &self,
        now: f64,
        way: &[Leg],
        graph: &TrackGraph,
        track: &super::Track,
    ) -> Vec<f64> {
        let train = self.train(now, way, graph, track);
        train.map_or_else(Vec::new, |train| train.arrivals(now, self.length))
    }
}

impl Player {
    /// The track it needs next, up to `reach` metres from it.
    pub(super) fn ahead_within(&self, reach: Option<f32>) -> Vec<Stretch> {
        let mut left = reach.unwrap_or(f32::INFINITY);
        let forward = |ribbon| self.way.iter().find(|leg| leg.ribbon == ribbon);
        let mut found = Vec::new();
        for &(ribbon, from, to) in &self.ahead {
            if left <= 0.0 {
                break;
            }
            let length = (to - from).min(left);
            found.push(match forward(ribbon) {
                Some(leg) if !leg.forward => (ribbon, to - length, to),
                _ => (ribbon, from, from + length),
            });
            left -= to - from;
        }
        found
    }
}

impl Train {
    /// What it has booked and still needs.
    fn live(&self) -> impl Iterator<Item = &Booking> {
        let bookings = self.bookings.iter().filter(|_| self.is_bound());
        bookings.filter(|booking| self.still_needs(booking))
    }

    /// Whether it uses a place before another train.
    fn beats(&self, own: &Booking, other: &Self, theirs: &Booking) -> bool {
        let inside = |train: &Self| train.holds.meetings.contains(&own.meeting);
        if inside(self) != inside(other) {
            return inside(self);
        }
        let apart = own.until <= theirs.from || theirs.until <= own.from;
        let [ours, others] = [self, other].map(|train| priority(train.service.class));
        if apart || ours == others {
            own.from < theirs.from
        } else {
            ours > others
        }
    }

    /// The ribbons from where it is to the end of its way.
    fn legs_left(&self) -> Vec<Leg> {
        let sections = self.course.iter().flat_map(|course| &course.sections);
        let spans = sections.flat_map(|section| &section.spans);
        spans.skip(self.order()).map(|span| span.leg).collect()
    }
}

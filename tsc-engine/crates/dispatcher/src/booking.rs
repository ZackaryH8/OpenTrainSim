//! When a train will have the use of the places where lines meet on its way, worked out ahead
//! (spec: `dispatcher.md`).

use crate::course::Section;
use crate::train::{State, Train};

/// The step a train is run ahead in, seconds.
const STEP: f32 = 2.0;
/// The most steps one is run ahead: over eleven hours on the move.
const STEPS: usize = 20_000;

/// The use of a place where lines meet, for one pass over it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Booking {
    pub meeting: usize,
    /// How many ribbons of the whole way lie before it.
    pub order: usize,
    /// The section of the way it is on.
    pub section: usize,
    /// Where the signal before it stands on that. Below any place if there is none.
    pub signal: f32,
    /// Where the leading end is once the train is clear of the track up to the next signal.
    pub clear: f32,
    /// Seconds after the scenario's start: when it would have to brake for the signal.
    pub from: f64,
    /// When it is clear. Infinite if it ends its way standing there.
    pub until: f64,
}

/// Where a train is at some time: how far on its section, and how far on it could stop.
struct Moment {
    time: f64,
    at: f32,
    reach: f32,
}

impl Train {
    /// Whether it has a way it is going by, or will.
    pub fn is_bound(&self) -> bool {
        let on_the_way = matches!(
            self.state,
            State::Waiting | State::Running | State::Standing { .. }
        );
        on_the_way && self.course.is_some()
    }

    /// Whether it has yet to come to or get clear of the place.
    pub fn still_needs(&self, booking: &Booking) -> bool {
        self.section < booking.section || self.section == booking.section && self.at < booking.clear
    }

    /// The places where lines meet on the rest of its way, in order, as if nothing held it up.
    /// `length` is its own.
    pub fn book(&self, now: f64, length: f32) -> Vec<Booking> {
        let mut bookings = Vec::new();
        if !self.is_bound() {
            return bookings;
        }
        let mut train = self.clone();
        let mut time = now;
        if train.state == State::Waiting {
            time = now.max(train.service.start);
            train.speed = train.service.start_speed;
            train.state = State::Running;
        }
        let mut trail = vec![train.moment(time)];
        for _ in 0..STEPS {
            let section = train.section;
            if !train.run_on(&mut time) {
                break;
            }
            if train.section != section {
                let from = trail.last().map_or(0.0, |moment| moment.at);
                train.book_section(section, &trail, length, time, &mut bookings);
                trail.clear();
                train.turn(section, from, length);
            }
            train.find_span();
            trail.push(train.moment(time));
        }
        let end = if train.state == State::Gone {
            time
        } else {
            f64::INFINITY
        };
        train.book_section(train.section, &trail, length, end, &mut bookings);
        bookings.retain(|booking| booking.until > now);
        bookings
    }

    /// When it gets to each of the calls left, seconds after the scenario's start, as if nothing
    /// held it up. Those it does not come to are left out at the end.
    pub fn arrivals(&self, now: f64, length: f32) -> Vec<f64> {
        let mut train = self.clone();
        let mut time = now;
        let mut arrivals = Vec::new();
        for _ in 0..STEPS {
            let (section, from) = (train.section, train.at);
            let there = match train.state {
                State::Standing { .. } => 1,
                _ => 0,
            };
            arrivals.resize(arrivals.len().max(train.call - self.call + there), time);
            if arrivals.len() >= self.calls_left().len() || !train.run_on(&mut time) {
                break;
            }
            if train.section != section {
                train.turn(section, from, length);
            }
            train.find_span();
        }
        arrivals
    }

    /// Goes on for a step with the whole way free, or leaves where it stands. False if it has
    /// come to an end.
    fn run_on(&mut self, time: &mut f64) -> bool {
        match self.state {
            State::Standing { until } => {
                *time = time.max(until);
                self.leave(*time);
            }
            State::Running => {
                self.claimed = f32::INFINITY;
                *time += f64::from(STEP);
                self.step(STEP, *time);
            }
            _ => return false,
        }
        true
    }

    /// It has turned round after `section`, where its leading end was at `from`: its rear leads
    /// now.
    fn turn(&mut self, section: usize, from: f32, length: f32) {
        let end = self.course.as_ref().map(|c| c.sections[section].end());
        self.at = (end.unwrap_or(0.0) - from + length).max(0.0);
    }

    fn moment(&self, time: f64) -> Moment {
        let braking = self.speed * self.speed / (2.0 * self.service.performance.deceleration);
        Moment {
            time,
            at: self.at,
            reach: self.at + braking,
        }
    }

    /// Finds the span for where it is on its section.
    fn find_span(&mut self) {
        let Some(section) = self.section() else {
            return;
        };
        let last = section.spans.len().saturating_sub(1);
        let ahead = section.spans.iter().skip(self.span);
        let passed = ahead.take_while(|span| span.end() <= self.at).count();
        self.span = (self.span + passed).min(last);
    }

    /// Adds the places of a section it went along by `trail`. It is off it at `end`, if it does
    /// not get clear of a place on it.
    fn book_section(
        &self,
        index: usize,
        trail: &[Moment],
        length: f32,
        end: f64,
        bookings: &mut Vec<Booking>,
    ) {
        let (Some(course), Some(last)) = (&self.course, trail.last()) else {
            return;
        };
        let Some(section) = course.sections.get(index) else {
            return;
        };
        for &(at, meeting) in &section.meetings {
            if at > last.at {
                break;
            }
            let (signal, next) = section.signals_around(at);
            let clear = next + length;
            let Some(first) = trail.iter().find(|moment| moment.reach >= signal) else {
                continue;
            };
            let off = trail.partition_point(|moment| moment.at < clear);
            let until = match trail.get(off) {
                Some(moment) => moment.time,
                // It ends its way beyond the place itself.
                None if last.at - length > at && end.is_infinite() => last.time,
                None => end,
            };
            bookings.push(Booking {
                meeting,
                order: course.order(index) + section.span_from(at),
                section: index,
                signal,
                clear,
                from: first.time,
                until,
            });
        }
    }
}

impl Section {
    /// The signals before and after a place.
    fn signals_around(&self, at: f32) -> (f32, f32) {
        let next = self.signals.partition_point(|&signal| signal <= at);
        let before = next.checked_sub(1).map(|before| self.signals[before]);
        let after = self.signals.get(next).copied();
        (
            before.unwrap_or(f32::NEG_INFINITY),
            after.unwrap_or(f32::INFINITY),
        )
    }

    /// The span that begins at a place.
    fn span_from(&self, at: f32) -> usize {
        self.spans.partition_point(|span| span.start < at)
    }
}

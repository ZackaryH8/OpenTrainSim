//! One train on its way: how fast it goes, where it stands and when it leaves.

use world::{Leg, TrackFollower};

use crate::booking::Booking;
use crate::course::{Course, Section};
use crate::holds::Holds;
use crate::profile::braking_from;
use crate::{Call, Job, Performance, Service};

/// How near its stopping place a train has got there, metres. Less than this is lost in rounding
/// on a long way.
const THERE: f32 = 0.05;
/// How far before the track it may not go on to a train stops, metres.
const SHORT: f32 = 10.0;
/// The longest step the speed is worked out in, seconds.
const STEP: f64 = 0.1;

/// What a train is doing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum State {
    /// Its time to set off has not come.
    Waiting,
    /// On its way, moving or held up.
    Running,
    /// At a call, until so many seconds after the scenario's start.
    Standing { until: f64 },
    /// There is no way to go on by. Another is looked for at `retry`.
    Lost { retry: f64 },
    /// It has made all its calls and stays where it is.
    Finished,
    /// It has gone into a portal and is to be taken off the route.
    Gone,
}

/// People get on and off a train that stands.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Boarding {
    /// Seconds after the scenario's start when the train leaves at the earliest.
    pub until: f64,
    /// Nobody is left aboard afterwards.
    pub unloads: bool,
}

/// How a train moves in a step, both positive towards where its front faces.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Motion {
    pub metres: f32,
    /// m/s at the end of the step.
    pub speed: f32,
}

/// A train the computer drives.
#[derive(Debug, Clone)]
pub(crate) struct Train {
    pub service: Service,
    pub state: State,
    /// Its way, for the calls from `first` on.
    pub course: Option<Course>,
    first: usize,
    /// The section of its way it is on, and the span its leading end is on.
    pub section: usize,
    pub span: usize,
    /// The next call.
    pub call: usize,
    /// It goes with its front ahead.
    pub front_leads: bool,
    /// Where its leading end is on the section, metres.
    pub at: f32,
    /// How far along the section it may go.
    pub claimed: f32,
    pub holds: Holds,
    /// m/s, the way it goes.
    pub speed: f32,
    /// The job of the call it has come to, until it is taken to be done.
    pub job: Option<Job>,
    /// When it gets to the places where lines meet, and when that was worked out.
    pub bookings: Vec<Booking>,
    pub booked: Option<f64>,
    /// Since when it has asked for track in vain.
    pub held: Option<f64>,
}

impl Train {
    pub fn new(service: Service) -> Self {
        Self {
            service,
            state: State::Waiting,
            course: None,
            first: 0,
            section: 0,
            span: 0,
            call: 0,
            front_leads: true,
            at: 0.0,
            claimed: 0.0,
            holds: Holds::default(),
            speed: 0.0,
            job: None,
            bookings: Vec::new(),
            booked: None,
            held: None,
        }
    }

    /// A driver with no instructions.
    pub fn idle() -> Self {
        let service = Service {
            calls: Vec::new(),
            start: 0.0,
            start_speed: 0.0,
            class: 0,
            electric: false,
            performance: Performance::of(&[], 0.0),
        };
        Self {
            state: State::Finished,
            ..Self::new(service)
        }
    }

    /// The calls not made yet.
    pub fn calls_left(&self) -> &[Call] {
        self.service.calls.get(self.call..).unwrap_or_default()
    }

    /// Sends it by `course`, which leads to the calls left. `first` is the first leg of it.
    pub fn send(&mut self, course: Course, first: Leg, ends: [TrackFollower; 2]) {
        self.course = Some(course);
        self.first = self.call;
        self.section = 0;
        self.span = 0;
        self.front_leads = Leg::from(ends[0]) == first;
        self.locate(ends);
        self.claimed = self.at;
        self.booked = None;
    }

    pub fn section(&self) -> Option<&Section> {
        self.course.as_ref()?.sections.get(self.section)
    }

    /// Finds its leading end on its way. False if it is off it.
    pub fn locate(&mut self, ends: [TrackFollower; 2]) -> bool {
        let lead = ends[usize::from(!self.front_leads)];
        let place = |section: &Section| section.locate(lead, self.span);
        let Some((span, at)) = self.section().and_then(place) else {
            return false;
        };
        (self.span, self.at) = (span, at);
        true
    }

    /// Where its way has yet to turn round: the leg it is on when it does.
    pub fn turns_ahead(&self) -> impl Iterator<Item = Leg> + '_ {
        let sections = self.course.as_ref();
        let ahead = sections.and_then(|course| course.sections.get(self.section..));
        let ahead = ahead.unwrap_or_default();
        // It turns at the end of each but the last.
        let turning = ahead.iter().take(ahead.len().saturating_sub(1));
        turning.filter_map(|section| Some(section.spans.last()?.leg))
    }

    /// The number of the span it is on, counted from the start of its way.
    pub fn order(&self) -> usize {
        let before = self.course.as_ref().map_or(0, |c| c.order(self.section));
        before + self.span
    }

    /// Where on this section it next stands: at a call or to turn round.
    pub fn goal(&self) -> f32 {
        let Some(section) = self.section() else {
            return self.at;
        };
        let marks = section.marks.iter();
        let mut left = marks.filter(|mark| mark.call + self.first >= self.call);
        let stand = left.find(|mark| self.service.calls[mark.call + self.first].stands());
        stand.map_or(section.halt, |mark| mark.at)
    }

    /// Whether it is time to ask for more track, so that it need not brake for want of it.
    pub fn wants_more(&self) -> bool {
        /// Seconds ahead of time.
        const EARLY: f32 = 4.0;
        let braking = self.speed * self.speed / (2.0 * self.service.performance.deceleration);
        let needs = self.at + braking + self.speed * EARLY + 3.0 * SHORT;
        self.state == State::Running && self.claimed < self.goal() && needs > self.claimed
    }

    /// Goes on for `seconds` up to `now`. `ends` is where its front and its back are, facing
    /// outwards.
    pub fn drive(&mut self, now: f64, seconds: f64, ends: [TrackFollower; 2]) -> Motion {
        if let State::Standing { until } = self.state
            && now >= until
        {
            self.leave(now);
        }
        if self.state != State::Running || self.course.is_none() {
            self.speed = 0.0;
            return Motion::default();
        }
        if !self.locate(ends) {
            self.lose_way(now);
            return Motion::default();
        }
        let sign = if self.front_leads { 1.0 } else { -1.0 };
        let steps = (seconds / STEP).ceil().max(1.0);
        let mut metres = 0.0;
        for _ in 0..steps as usize {
            metres += self.step((seconds / steps) as f32, now);
            if self.state != State::Running {
                break;
            }
        }
        Motion {
            metres: metres * sign,
            speed: self.speed * sign,
        }
    }

    pub(crate) fn step(&mut self, seconds: f32, now: f64) -> f32 {
        let goal = self.goal();
        let end = if self.claimed >= goal {
            goal
        } else {
            self.claimed - SHORT
        };
        let left = (end - self.at).max(0.0);
        // A way whose last call is passed at speed is not braked for: the train comes to its
        // end at that speed and is moved no further.
        let free = self.claimed >= goal && self.passes_its_last_call();
        let faster = self.speed + self.service.performance.acceleration * seconds;
        self.speed = faster.min(self.allowed(left, free));
        let mut moved = self.speed * seconds;
        if left <= THERE || moved >= left {
            moved = left;
            self.speed = 0.0;
        }
        self.at += moved;
        self.pass_calls();
        if self.state == State::Running && self.claimed >= goal && goal - self.at <= THERE {
            self.speed = 0.0;
            self.arrive(now);
        }
        moved
    }

    /// Whether this is the last part of its way and ends at a call it does not stand at.
    fn passes_its_last_call(&self) -> bool {
        let sections = self.course.as_ref().map_or(0, |c| c.sections.len());
        let last = self.service.calls.last();
        self.section + 1 == sections && last.is_some_and(|c| c.speed > 0.0 && !c.portal)
    }

    /// The most it may do here, with `left` metres to where it has to stand, or with `free`
    /// to where its way runs out.
    fn allowed(&self, left: f32, free: bool) -> f32 {
        let braking = self.service.performance.deceleration;
        let to = |speed: f32, at: f32| braking_from(speed, braking, at - self.at);
        let stop = if free {
            f32::INFINITY
        } else {
            braking_from(0.0, braking, left)
        };
        let mut allowed = stop.min(self.service.performance.top_speed);
        let Some(section) = self.section() else {
            return 0.0;
        };
        for span in &section.spans[self.span..] {
            // From further off no limit is felt yet.
            if to(0.0, span.start) > allowed {
                break;
            }
            allowed = allowed.min(to(span.limit, span.start));
        }
        for slow in section.slows.iter().filter(|slow| slow.to > self.at) {
            allowed = allowed.min(to(slow.limit, slow.from));
        }
        let passed = section.marks.iter().filter_map(|mark| {
            let call = self.service.calls.get(mark.call + self.first)?;
            let ahead = mark.call + self.first >= self.call && !call.waypoint;
            (ahead && call.speed > 0.0).then(|| to(call.speed, mark.at))
        });
        passed.fold(allowed, f32::min)
    }

    /// Ticks off the calls it need not stand at once it is there.
    fn pass_calls(&mut self) {
        while let Some(section) = self.section()
            && let Some(mark) = section
                .marks
                .iter()
                .find(|mark| mark.call + self.first == self.call)
            && let Some(call) = self.service.calls.get(self.call)
            && !call.stands()
            && mark.at - self.at <= THERE
        {
            let portal = call.portal;
            self.call += 1;
            if portal {
                self.state = State::Gone;
                return;
            }
            if self.call >= self.service.calls.len() {
                self.speed = 0.0;
                self.state = State::Finished;
                return;
            }
        }
    }

    /// It has come to where it stands: at a call, or to turn round.
    fn arrive(&mut self, now: f64) {
        let here = self.section().is_some_and(|section| {
            let mut marks = section.marks.iter();
            marks
                .any(|mark| mark.call + self.first == self.call && mark.at - self.at <= 2.0 * THERE)
        });
        match self.service.calls.get(self.call).filter(|_| here) {
            Some(call) => {
                self.job.clone_from(&call.job);
                let until = (now + call.stay).max(call.earliest);
                self.state = State::Standing { until };
            }
            None => self.go_on(now),
        }
    }

    /// Set while it stands for people to get on and off.
    pub fn boarding(&self) -> Option<Boarding> {
        let State::Standing { until } = self.state else {
            return None;
        };
        let call = self.service.calls.get(self.call);
        call.filter(|call| call.passengers).map(|call| Boarding {
            until,
            unloads: call.unloads,
        })
    }

    /// Its time at a call is over.
    pub(crate) fn leave(&mut self, now: f64) {
        self.call += 1;
        self.state = State::Running;
        let marks = self.section().map_or(&[][..], |section| &section.marks);
        if self.calls_left().is_empty() {
            self.state = State::Finished;
        } else if marks.iter().all(|m| m.call + self.first < self.call) {
            self.go_on(now);
        }
    }

    /// Turns round if its way goes on in the other direction. It stands.
    fn go_on(&mut self, now: f64) {
        let sections = self.course.as_ref().map_or(0, |c| c.sections.len());
        let halt = self.section().map_or(0.0, |section| section.halt);
        if halt - self.at > 2.0 * THERE {
            return;
        }
        if self.section + 1 >= sections {
            self.lose_way(now);
            return;
        }
        self.section += 1;
        self.span = 0;
        self.front_leads = !self.front_leads;
        // Until it is found on the new section: it holds nothing ahead there.
        self.at = 0.0;
        self.claimed = 0.0;
    }

    /// It is off its way, or that is at an end: another is needed.
    pub fn lose_way(&mut self, now: f64) {
        self.course = None;
        self.speed = 0.0;
        self.state = State::Lost { retry: now };
    }
}

impl Call {
    /// Whether the train stands there.
    fn stands(&self) -> bool {
        !self.waypoint && !self.portal && self.speed == 0.0
    }
}

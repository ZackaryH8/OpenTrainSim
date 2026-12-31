//! The way of a train as straight lines in metres, one for each stretch between turning round.

use std::collections::HashMap;

use world::{Guid, Leg, LineUse, TrackFollower, TrackGraph};

use crate::{Call, MPH, Performance, Stretch};

/// Metres to spare beyond points that a train turns round behind.
const CLEARANCE: f32 = 30.0;

/// The track, as far as it matters for running trains.
#[derive(Debug, Clone, Default)]
pub struct Track {
    pub lines: HashMap<Guid, LineUse>,
    /// The signals trains stop at, by ribbon: metres along it, and whether for trains towards its
    /// finish.
    pub signals: HashMap<Guid, Vec<(f32, bool)>>,
    /// The stopping signals that have a speed for a way past them, by the ribbon of their first
    /// link.
    pub speeds: HashMap<Guid, Vec<SignalSpeed>>,
}

/// A signal with speeds for ways past it.
#[derive(Debug, Clone, PartialEq)]
pub struct SignalSpeed {
    /// Where its first link is, metres along the ribbon.
    pub at: f32,
    /// Whether it is for trains towards the ribbon's finish.
    pub forward: bool,
    /// All its further links, also those without a speed.
    pub links: Vec<LinkSpeed>,
}

/// The speed of one further link of a signal.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LinkSpeed {
    pub ribbon: Guid,
    pub at: f32,
    pub forward: bool,
    /// m/s; 0 for none.
    pub speed: f32,
}

/// A part of a section on which a signal holds the speed down.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Slow {
    pub from: f32,
    pub to: f32,
    /// m/s.
    pub limit: f32,
}

/// One ribbon of a section.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Span {
    pub leg: Leg,
    /// Where it begins, metres from the start of the section.
    pub start: f32,
    pub length: f32,
    /// The most the train does on it, m/s.
    pub limit: f32,
}

impl Span {
    pub fn end(&self) -> f32 {
        self.start + self.length
    }

    /// Metres from the start of the section to a place on this ribbon.
    pub fn along(&self, at: f32) -> f32 {
        if self.leg.forward {
            self.start + at
        } else {
            self.end() - at
        }
    }

    /// The part of the ribbon between two places of the section, if any of it is.
    fn between(&self, from: f32, to: f32) -> Option<Stretch> {
        let (from, to) = (from.max(self.start), to.min(self.end()));
        if from > to {
            return None;
        }
        let ends = if self.leg.forward {
            (from - self.start, to - self.start)
        } else {
            (self.end() - to, self.end() - from)
        };
        Some((self.leg.ribbon, ends.0, ends.1))
    }
}

/// Where a call is made on the way.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Mark {
    /// Which of the calls it is.
    pub call: usize,
    pub at: f32,
}

/// What a train goes over without turning round.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Section {
    pub spans: Vec<Span>,
    /// Where signals for it stand.
    pub signals: Vec<f32>,
    /// Where lines meet or cross, and which place of the route each is.
    pub meetings: Vec<(f32, usize)>,
    /// Where signals set a lower speed.
    pub slows: Vec<Slow>,
    /// The calls made on it, in order.
    pub marks: Vec<Mark>,
    /// How far the front goes: the last call, or far enough to turn round.
    pub halt: f32,
}

impl Section {
    pub fn end(&self) -> f32 {
        self.spans.last().map_or(0.0, Span::end)
    }

    /// Where a place is on it, facing the way it goes, looking from the span `from` on. Returns
    /// the span too.
    pub fn locate(&self, place: TrackFollower, from: usize) -> Option<(usize, f32)> {
        let leg = Leg::from(place);
        let mut spans = self.spans.iter().enumerate().skip(from);
        let (index, span) = spans.find(|(_, span)| span.leg == leg)?;
        Some((index, span.along(place.at)))
    }

    /// The track between two places of it.
    pub fn stretches(&self, from: f32, to: f32) -> impl Iterator<Item = Stretch> + '_ {
        let spans = self.spans.iter();
        spans.filter_map(move |span| span.between(from, to))
    }

    /// The places where lines meet between two of its own.
    pub fn meetings(&self, from: f32, to: f32) -> impl Iterator<Item = usize> + '_ {
        let all = self.meetings.iter();
        all.filter(move |(at, _)| (from..to).contains(at))
            .map(|&(_, which)| which)
    }

    /// The indices of the spans between two places.
    pub fn spans_between(&self, from: f32, to: f32) -> impl Iterator<Item = usize> + '_ {
        let spans = self.spans.iter().enumerate();
        spans
            .filter(move |(_, span)| span.start < to && span.end() > from)
            .map(|(index, _)| index)
    }
}

/// The whole way of a train.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Course {
    pub sections: Vec<Section>,
}

impl Course {
    /// `reached` is how many legs of `way` lead to each of the first `calls` (see
    /// [`world::Router::way_by_stop`]). `length` is the train's.
    pub fn new(
        way: &[Leg],
        reached: &[usize],
        calls: &[Call],
        (graph, track): (&TrackGraph, &Track),
        able: &Performance,
        length: f32,
    ) -> Self {
        let mut sections = vec![Section::default()];
        // Which section and span each leg is.
        let mut places = Vec::new();
        for (index, &leg) in way.iter().enumerate() {
            let before = index.checked_sub(1).map(|before| way[before]);
            if before == Some(leg.turned()) {
                sections.push(Section::default());
            }
            let last = sections.len() - 1;
            let section = &mut sections[last];
            // The call this leg leads to says how fast.
            let leads_to = reached.iter().position(|&count| index < count);
            let calls_on = leads_to.map_or(&[][..], |call| &calls[call..]);
            let stop = calls_on.iter().find(|call| !call.waypoint);
            let start = section.end();
            if let Some(before) = section.spans.last()
                && let Some(place) = graph
                    .meeting_at(before.leg.ribbon, before.leg.left().1)
                    .or_else(|| graph.meeting_at(leg.ribbon, leg.entered().1))
            {
                section.meetings.push((start, place));
            }
            let limit = track.lines.get(&leg.ribbon).map_or(i32::MAX, |l| l.limit);
            let limit = if limit > 0 { limit as f32 } else { f32::MAX };
            let span = Span {
                leg,
                start,
                length: graph.length(leg.ribbon).unwrap_or(0.0),
                limit: able.top_speed.min(limit * MPH) * stop.map_or(1.0, |stop| stop.performance),
            };
            let signals = track.signals.get(&leg.ribbon).into_iter().flatten();
            let facing = signals.filter(|(_, forward)| *forward == leg.forward);
            section
                .signals
                .extend(facing.map(|&(at, _)| span.along(at)));
            section.spans.push(span);
            places.push((last, section.spans.len() - 1));
        }
        for (call, &count) in reached.iter().enumerate() {
            let Some(&(section, last)) = count.checked_sub(1).and_then(|at| places.get(at)) else {
                continue;
            };
            let section = &mut sections[section];
            let at = far_end(&section.spans[..=last], &calls[call].stretches);
            // A call never comes before the one ahead of it.
            let least = section.marks.last().map_or(0.0, |mark| mark.at);
            let at = at.max(least);
            section.marks.push(Mark { call, at });
        }
        for index in 0..sections.len() {
            let next = sections.get(index + 1);
            let halt = next.map(|next| turning_place(&sections[index], next, calls, length));
            let section = &mut sections[index];
            section.signals.sort_by(f32::total_cmp);
            section.slows = slows(section, track);
            let last = section.marks.last().map_or(section.end(), |mark| mark.at);
            section.halt = halt.unwrap_or(last);
        }
        Self { sections }
    }

    /// How many spans lie before each section.
    pub fn order(&self, section: usize) -> usize {
        let before = self.sections.iter().take(section);
        before.map(|section| section.spans.len()).sum()
    }
}

/// The speeds of signals for the way the section takes past them. Each holds from its signal to
/// the first of its links on the way, or until another signal sets one.
fn slows(section: &Section, track: &Track) -> Vec<Slow> {
    let heads = section.spans.iter().flat_map(|span| {
        let speeds = track.speeds.get(&span.leg.ribbon).into_iter().flatten();
        let facing = speeds.filter(|signal| signal.forward == span.leg.forward);
        facing.map(|signal| (span.along(signal.at), signal))
    });
    let slow = heads.filter_map(|(from, signal)| {
        let passed = signal.links.iter().filter_map(|link| {
            let leg =
                |span: &&Span| span.leg.ribbon == link.ribbon && span.leg.forward == link.forward;
            let at = section.spans.iter().filter(leg).map(|s| s.along(link.at));
            let mut ahead = at.filter(|&at| at > from);
            ahead.next().map(|at| (at, link.speed))
        });
        let (to, limit) = passed.min_by(|a, b| a.0.total_cmp(&b.0))?;
        (limit > 0.0).then_some(Slow { from, to, limit })
    });
    let mut slows: Vec<Slow> = slow.collect();
    slows.sort_by(|a, b| a.from.total_cmp(&b.from));
    for index in 1..slows.len() {
        let next = slows[index].from;
        let before = &mut slows[index - 1];
        before.to = before.to.min(next);
    }
    slows
}

/// The far end of the marker that the last of `spans` lies on.
// An end of a marker is arrived at only going out of it (`sub_180DA4EB0`), so it is the far one.
fn far_end(spans: &[Span], marker: &[Stretch]) -> f32 {
    let on = |span: &Span| {
        let stretches = marker.iter().filter(|part| part.0 == span.leg.ribbon);
        let ends = stretches.map(|&(_, from, to)| if span.leg.forward { to } else { from });
        ends.map(|at| span.along(at)).reduce(f32::max)
    };
    let last = spans.last().map_or(0.0, Span::end);
    spans.last().and_then(on).map_or(last, |at| at.min(last))
}

/// Where a train on `section` stands to go on by `next`: at its call, if it stands at one on the
/// track they share, else with its rear clear of the points it goes back over.
fn turning_place(section: &Section, next: &Section, calls: &[Call], length: f32) -> f32 {
    let mut shared = section.end();
    for (span, back) in section.spans.iter().rev().zip(&next.spans) {
        if back.leg != span.leg.turned() {
            break;
        }
        shared = span.start;
    }
    let clear = (shared + length + CLEARANCE).min(section.end());
    let stands = |mark: &&Mark| calls[mark.call].speed == 0.0 && !calls[mark.call].waypoint;
    let last = section.marks.iter().rev().find(stands);
    last.filter(|mark| mark.at >= shared)
        .map_or(clear, |mark| mark.at)
}

/// A place on a way where the train turns round.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Turn {
    /// Which leg of the way it is on. The next is the same ribbon the other way.
    pub leg: usize,
    pub ribbon: Guid,
    /// Metres along the ribbon.
    pub at: f32,
}

/// Where a train of this `length` turns round on `way`. `reached` is how many of its legs lead to
/// each of the first `calls`.
pub fn turns(
    way: &[Leg],
    reached: &[usize],
    calls: &[Call],
    graph: &TrackGraph,
    length: f32,
) -> Vec<Turn> {
    // Only the places count here, not the speeds.
    let able = Performance {
        acceleration: 1.0,
        deceleration: 1.0,
        top_speed: f32::MAX,
    };
    let track = Track::default();
    let course = Course::new(way, reached, calls, (graph, &track), &able, length);
    let turning = course.sections.len().saturating_sub(1);
    let sections = course.sections.iter().take(turning).enumerate();
    let turns = sections.filter_map(|(index, section)| {
        let span = section.spans.iter().rfind(|s| s.start <= section.halt)?;
        let along = (section.halt - span.start).min(span.length);
        Some(Turn {
            leg: course.order(index + 1) - 1,
            ribbon: span.leg.ribbon,
            at: if span.leg.forward {
                along
            } else {
                span.length - along
            },
        })
    });
    turns.collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::holds::tests::{call, line, loop_line};

    fn legs(list: &[(u64, bool)]) -> Vec<Leg> {
        let legs = list.iter().map(|&(id, forward)| Leg {
            ribbon: Guid([id, 0]),
            forward,
        });
        legs.collect()
    }

    const ABLE: Performance = Performance {
        acceleration: 0.5,
        deceleration: 0.5,
        top_speed: 40.0,
    };

    #[test]
    fn a_way_is_measured_from_where_it_begins() {
        let (graph, track) = line();
        let mut there = call(3, 200.0, 800.0);
        there.performance = 0.5;
        let way = legs(&[(1, true), (2, true), (3, true)]);
        let course = Course::new(&way, &[3], &[there], (&graph, &track), &ABLE, 100.0);
        let [section] = &course.sections[..] else {
            panic!("{course:?}");
        };
        assert_eq!(
            section.marks,
            [Mark {
                call: 0,
                at: 2800.0
            }]
        );
        assert_eq!(section.halt, 2800.0);
        assert_eq!(section.signals, [900.0, 1900.0, 2900.0]);
        // 60 mph at half the performance, on ribbon 2 only 20 mph.
        let limits: Vec<_> = section.spans.iter().map(|span| span.limit).collect();
        assert!((limits[0] - 13.41).abs() < 0.01 && (limits[1] - 4.47).abs() < 0.01);
        let held: Vec<_> = section.stretches(900.0, 1100.0).collect();
        assert_eq!(
            held,
            [(Guid([1, 0]), 900.0, 1000.0), (Guid([2, 0]), 0.0, 100.0)]
        );
    }

    #[test]
    fn a_signal_slows_the_way_up_to_its_link_that_the_way_passes() {
        let (graph, mut track) = line();
        let link = |ribbon, at, speed| LinkSpeed {
            ribbon: Guid([ribbon, 0]),
            at,
            forward: true,
            speed,
        };
        let signal = |at, links| SignalSpeed {
            at,
            forward: true,
            links,
        };
        let way = legs(&[(1, true), (2, true), (3, true)]);
        let calls = [call(3, 200.0, 800.0)];
        let slows = |track: &Track| {
            let course = Course::new(&way, &[3], &calls, (&graph, track), &ABLE, 100.0);
            let slows = course.sections[0].slows.iter();
            slows.map(|s| (s.from, s.to, s.limit)).collect::<Vec<_>>()
        };
        // The way does not go past the link on ribbon 9, and passes a signal on the way to the
        // other one.
        let far = signal(900.0, vec![link(9, 100.0, 1.0), link(3, 100.0, 5.0)]);
        track.speeds.insert(Guid([1, 0]), vec![far]);
        assert_eq!(slows(&track), [(900.0, 2100.0, 5.0)]);
        // A later signal's speed takes over, though it is higher.
        let near = signal(500.0, vec![link(3, 500.0, 9.0)]);
        track.speeds.insert(Guid([2, 0]), vec![near]);
        assert_eq!(slows(&track), [(900.0, 1500.0, 5.0), (1500.0, 2500.0, 9.0)]);
        // The first link passed counts, also when it has no speed.
        let none = signal(900.0, vec![link(3, 100.0, 5.0), link(2, 100.0, 0.0)]);
        track.speeds.insert(Guid([1, 0]), vec![none]);
        assert_eq!(slows(&track), [(1500.0, 2500.0, 9.0)]);
    }

    #[test]
    fn a_train_that_goes_back_over_points_clears_them_first() {
        let (graph, track) = loop_line();
        // Up the main line past the points at its end, then back down the loop.
        let way = legs(&[(1, true), (2, true), (4, true), (4, false), (3, false)]);
        let calls = [call(3, 100.0, 900.0)];
        let course = Course::new(&way, &[5], &calls, (&graph, &track), &ABLE, 100.0);
        assert_eq!(course.sections.len(), 2);
        assert_eq!(course.sections[0].halt, 2000.0 + 100.0 + CLEARANCE);
        // Going down, the far end of the marker is the lower one.
        assert_eq!(course.sections[1].halt, 1000.0 + 900.0);
        assert_eq!(course.sections[1].meetings.len(), 1);
        // It turns 130 m into the ribbon beyond the points.
        let turn = Turn {
            leg: 2,
            ribbon: Guid([4, 0]),
            at: 100.0 + CLEARANCE,
        };
        assert_eq!(turns(&way, &[5], &calls, &graph, 100.0), [turn]);
        assert_eq!(turns(&way[..3], &[3], &calls, &graph, 100.0), []);
    }
}

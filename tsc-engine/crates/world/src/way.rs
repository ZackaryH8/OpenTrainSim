//! Finding the way along the track to where a train is going (spec: `dispatcher.md`).

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, HashSet};

use crate::track_rules::LineType;
use crate::{End, Guid, Property, PropertyKind, TrackFollower, TrackGraph, TrackRules};

/// What turning round costs a way, in metres.
const TURNING: f32 = 1000.0;

/// Metres to spare beyond points that a train turns round behind.
const CLEARANCE: f32 = 30.0;

/// How near stretches of a property have to come to count as one, metres.
const GAP: f32 = 0.5;

/// Which lines a train is sent over, and whether slow ones are good for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Traffic {
    Passenger,
    Freight,
    Other,
}

impl Traffic {
    /// Of a driver's `ServiceClass`.
    pub fn of(service_class: i32) -> Self {
        match service_class {
            2 | 3 | 10 => Self::Passenger,
            4..=9 => Self::Freight,
            _ => Self::Other,
        }
    }
}

/// What the search knows of one ribbon.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LineUse {
    /// The lowest speed limit on it.
    pub limit: i32,
    pub passenger: bool,
    pub freight: bool,
    pub electrified: bool,
}

impl LineUse {
    /// `rules` are those of the ribbon's track rule. Without one it is open to all.
    pub fn new(length: f32, properties: &[Property], rules: Option<&TrackRules>) -> Self {
        let mut line = Self {
            limit: i32::MAX,
            passenger: true,
            freight: true,
            electrified: true,
        };
        // How far the limits, line types and wires laid on the track reach without a gap.
        let mut spans = [[0.0f32; 2]; 3];
        let open_to = |line: &mut Self, kind: LineType| {
            line.passenger &= kind != LineType::Freight;
            line.freight &= kind != LineType::Passenger;
        };
        for property in properties {
            let which = match &property.kind {
                PropertyKind::SpeedLimit { primary, .. } => {
                    line.limit = line.limit.min(*primary);
                    0
                }
                PropertyKind::LineType(name) => {
                    open_to(&mut line, LineType::named(name));
                    1
                }
                PropertyKind::Electrification(name) => {
                    line.electrified &= name != "None";
                    2
                }
                _ => continue,
            };
            let [from, to] = &mut spans[which];
            if property.from > *to + GAP {
                *from = property.from;
            }
            *to = property.to;
        }
        let Some(rules) = rules else {
            return line;
        };
        let covered = spans.map(|[from, to]| from <= GAP && to >= length - GAP);
        if !covered[0] {
            line.limit = line.limit.min(rules.primary);
        }
        if !covered[1] {
            open_to(&mut line, rules.line);
        }
        if !covered[2] {
            line.electrified &= rules.electrified;
        }
        line
    }
}

/// One ribbon of a way, and whether it is gone over towards its finish.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Leg {
    pub ribbon: Guid,
    pub forward: bool,
}

impl Leg {
    /// The end it is entered by.
    pub fn entered(self) -> (Guid, End) {
        let end = if self.forward {
            End::Start
        } else {
            End::Finish
        };
        (self.ribbon, end)
    }

    /// The end it is left by.
    pub fn left(self) -> (Guid, End) {
        self.turned().entered()
    }

    /// The same ribbon the other way.
    pub fn turned(self) -> Self {
        Self {
            forward: !self.forward,
            ..self
        }
    }
}

impl From<TrackFollower> for Leg {
    fn from(place: TrackFollower) -> Self {
        Self {
            ribbon: place.ribbon,
            forward: place.forward,
        }
    }
}

/// A place a train goes to.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Stop {
    /// The ribbons its marker lies on.
    pub ribbons: Vec<Guid>,
    /// The train may turn round on the way there.
    pub reversing: bool,
}

/// Finds ways for one train.
#[derive(Debug, Clone, Copy)]
pub struct Router<'a> {
    pub graph: &'a TrackGraph,
    pub lines: &'a HashMap<Guid, LineUse>,
    pub traffic: Traffic,
    /// It needs wires or a live rail.
    pub electric: bool,
    /// Metres.
    pub length: f32,
}

/// A ribbon the search has got to.
struct Step {
    leg: Leg,
    before: Option<usize>,
    /// How many ribbons are gone back over first, having turned round.
    back: usize,
}

impl Router<'_> {
    /// The way by all of `stops` in turn, setting off from one of `starts`. It ends early at the
    /// last stop that can be reached.
    pub fn way(&self, starts: &[TrackFollower], stops: &[Stop]) -> Vec<Leg> {
        self.way_by_stop(starts, stops).0
    }

    /// As [`Self::way`], with how many of the legs lead up to and over each stop reached.
    pub fn way_by_stop(&self, starts: &[TrackFollower], stops: &[Stop]) -> (Vec<Leg>, Vec<usize>) {
        let mut way: Vec<Leg> = Vec::new();
        let mut reached = Vec::new();
        for stop in stops {
            let from: Vec<_> = match way.last() {
                // At a stop the train can turn round.
                Some(&last) => vec![(last, 0.0), (last.turned(), TURNING)],
                None => {
                    let left = |place: &TrackFollower| {
                        let length = self.graph.length(place.ribbon).unwrap_or(0.0);
                        let left = if place.forward {
                            length - place.at
                        } else {
                            place.at
                        };
                        ((*place).into(), left * self.weight(place.ribbon))
                    };
                    starts.iter().map(left).collect()
                }
            };
            let Some(mut found) = self.find(&from, stop) else {
                break;
            };
            self.go_through(&mut found, stop);
            if way.last() == found.first() {
                way.pop();
            }
            way.append(&mut found);
            reached.push(way.len());
        }
        (way, reached)
    }

    /// What a metre of a ribbon counts for. Fast lines are better, but for freight slow ones.
    fn weight(&self, ribbon: Guid) -> f32 {
        let limit = self.lines.get(&ribbon).map_or(0, |line| line.limit) as f32;
        let weight = match self.traffic {
            Traffic::Freight => 0.99 + (limit - 20.0).clamp(0.0, 200.0) / 80.0 * 0.02,
            Traffic::Passenger | Traffic::Other => {
                0.9 + 40.0 / (limit + 20.0).clamp(0.0, 200.0) * 0.2
            }
        };
        weight.clamp(0.9, 1.1)
    }

    fn is_open(&self, leg: Leg) -> bool {
        self.graph.is_open(leg.ribbon, leg.forward)
            && self.lines.get(&leg.ribbon).is_none_or(|line| {
                (line.electrified || !self.electric)
                    && match self.traffic {
                        Traffic::Passenger => line.passenger,
                        Traffic::Freight => line.freight,
                        Traffic::Other => true,
                    }
            })
    }

    /// The legs a train that leaves by this end can go on to, with what each costs.
    fn ways_on(&self, from: (Guid, End)) -> impl Iterator<Item = (Leg, f32)> + '_ {
        let ways = self.graph.ways_on(from).iter();
        ways.filter_map(|&(ribbon, end)| {
            let leg = Leg {
                ribbon,
                forward: end == End::Start,
            };
            let length = self.graph.length(ribbon)?;
            self.is_open(leg)
                .then(|| (leg, length * self.weight(ribbon)))
        })
    }

    /// The best way from one of `starts`, each with its cost so far, onto the first ribbon of
    /// `stop`.
    fn find(&self, starts: &[(Leg, f32)], stop: &Stop) -> Option<Vec<Leg>> {
        // Whole millimetres have an order.
        let whole = |cost: f32| (cost * 1000.0) as u64;
        let mut steps: Vec<Step> = Vec::new();
        let mut open = BinaryHeap::new();
        for &(leg, cost) in starts {
            open.push(Reverse((whole(cost), steps.len())));
            steps.push(Step {
                leg,
                before: None,
                back: 0,
            });
        }
        let mut done = HashSet::new();
        while let Some(Reverse((cost, at))) = open.pop() {
            let leg = steps[at].leg;
            if !done.insert(leg) {
                continue;
            }
            if stop.ribbons.contains(&leg.ribbon) {
                return Some(trace(&steps, at));
            }
            let ways = self.ways_on(leg.left());
            let mut next: Vec<_> = ways.map(|(leg, more)| (leg, more, 0)).collect();
            if stop.reversing {
                self.turn_round(&steps, at, &mut next);
            }
            for (leg, more, back) in next {
                if !done.contains(&leg) {
                    open.push(Reverse((cost + whole(more), steps.len())));
                    steps.push(Step {
                        leg,
                        before: Some(at),
                        back,
                    });
                }
            }
        }
        None
    }

    /// Adds the ways a train can go that turns round at the end of step `at` and goes back over
    /// points it came by, to another way than it came. Only over those it is clear of now and
    /// was not a ribbon earlier.
    fn turn_round(&self, steps: &[Step], at: usize, next: &mut Vec<(Leg, f32, usize)>) {
        let clear = self.length + CLEARANCE;
        let length = |step: usize| self.graph.length(steps[step].leg.ribbon).unwrap_or(0.0);
        let (mut distance, mut back, mut here) = (0.0, 0, at);
        while distance < clear + length(at)
            && steps[here].back == 0
            && let Some(before) = steps[here].before
        {
            distance += length(here);
            back += 1;
            if distance >= clear && distance - length(at) < clear {
                let came = steps[before].leg.ribbon;
                let ways = self.ways_on(steps[here].leg.entered());
                next.extend(
                    ways.filter(|(leg, _)| leg.ribbon != came)
                        .map(|(leg, more)| (leg, TURNING + distance + more, back)),
                );
            }
            here = before;
        }
    }

    /// Carries a way on over all the ribbons the marker at its end lies on.
    fn go_through(&self, way: &mut Vec<Leg>, stop: &Stop) {
        while let Some(last) = way.last()
            && let Some((next, _)) = self
                .ways_on(last.left())
                .find(|(leg, _)| stop.ribbons.contains(&leg.ribbon) && !way.contains(leg))
        {
            way.push(next);
        }
    }
}

/// The legs of the way that ends with step `at`.
fn trace(steps: &[Step], at: usize) -> Vec<Leg> {
    let mut chain: Vec<_> = std::iter::successors(Some(at), |&at| steps[at].before).collect();
    chain.reverse();
    let mut way: Vec<Leg> = Vec::new();
    for at in chain {
        let Step { leg, back, .. } = steps[at];
        let over: Vec<_> = way
            .iter()
            .rev()
            .take(back)
            .map(|leg| leg.turned())
            .collect();
        way.extend(over);
        way.push(leg);
    }
    way
}

/// The legs at which `way` turns round: each is followed by the same ribbon the other way (see
/// `trace`). The train turns at the end it is left by.
pub fn turns(way: &[Leg]) -> Vec<Leg> {
    way.windows(2)
        .filter(|pair| pair[1] == pair[0].turned())
        .map(|pair| pair[0])
        .collect()
}

/// The points along `way` and the states of them it needs. Only what the way needs of each the
/// first time it comes to them.
pub fn points_along(graph: &TrackGraph, way: &[Leg]) -> Vec<(usize, Vec<u8>)> {
    /// How many ribbon ends apart the two sides of a slip can be.
    const SLIP: usize = 3;
    let mut found: Vec<(usize, Vec<u8>)> = Vec::new();
    let mut known: HashMap<usize, (usize, usize)> = HashMap::new();
    for (at, pair) in way.windows(2).enumerate() {
        let Some((junction, states)) = graph.joining(pair[0].left(), pair[1].entered()) else {
            continue;
        };
        match known.get(&junction) {
            None => {
                known.insert(junction, (found.len(), at));
                found.push((junction, states));
            }
            // The other side of a slip has its say too.
            Some(&(index, first)) if at - first <= SLIP => {
                let both = found[index].1.iter().copied();
                let both: Vec<u8> = both.filter(|state| states.contains(state)).collect();
                if !both.is_empty() {
                    found[index].1 = both;
                }
            }
            Some(_) => {}
        }
    }
    found
}

#[cfg(test)]
mod tests;

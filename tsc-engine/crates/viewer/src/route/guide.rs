//! The points set for the driven train, and the way they are set for (spec: `dispatcher.md`).
//!
//! Where a scenario gives the driver somewhere to go, the powered points along the way there are
//! set, and set again whenever something moved them. In free roam it is only the points the train
//! would come to from behind, whichever way it goes. Points worked by hand are left to the player.

use std::collections::HashSet;

use dispatcher::{Call, Journey, Place, Turn};
use world::{End, Leg, LineUse, Router, Stop, Traffic, points_along};

use super::*;
use crate::popup::Popup;
use crate::timetable::Stage;

/// Seconds between looks at the points.
const EVERY: f64 = 1.0;

/// How far from the train points are set in free roam, metres.
const ROAM: f32 = 5000.0;

/// Seconds a driver who has to keep to the way may be off it.
const ASTRAY: f64 = 60.0;

/// Slower than this, metres per second, a train stands.
const STANDING: f32 = 0.1;

/// The way of the driven train.
#[derive(Default)]
pub(super) struct Guide {
    /// What each ribbon is for. Read once, when the first way is looked for.
    pub lines: HashMap<Guid, LineUse>,
    /// Whether each junction is worked by hand, and so left to the player.
    pub by_hand: Vec<bool>,
    /// The driver has somewhere to go.
    pub tasked: bool,
    way: Vec<Leg>,
    /// The calls the way was looked for by, and how many legs lead to each that can be reached.
    calls: Vec<Call>,
    reached: Vec<usize>,
    /// When the train gets to each of `calls`, seconds after the scenario's start, as worked out
    /// last.
    pub(super) arrivals: Vec<Option<f64>>,
    /// Where the train turns round on the way to a target that has to be kept to.
    turns: Vec<Turn>,
    /// The `ServiceClass` of the driver.
    class: i32,
    /// How many of the calls the timetable had left at the last look.
    left: usize,
    /// How many legs lie behind the train.
    gone: usize,
    /// The place the last way was looked for from: another look there would find the same.
    looked: Option<Leg>,
    /// Seconds since the last look at the points.
    since: f64,
    /// Seconds off the way.
    astray: Option<f64>,
}

/// What the player is told of the way.
#[derive(Debug, PartialEq)]
enum Notice {
    /// Off it, with so many seconds to get back.
    Astray(u32),
    /// Off it for too long.
    Lost,
}

impl Guide {
    /// The way still to go, from the ribbon the train is on.
    pub fn ahead(&self) -> &[Leg] {
        self.way.get(self.gone..).unwrap_or_default()
    }

    /// The turns ahead that the route map marks.
    pub fn turns_ahead(&self) -> impl Iterator<Item = &Turn> {
        self.turns.iter().filter(|turn| turn.leg >= self.gone)
    }

    /// Whether the driver has somewhere to go and the way there has yet to be looked for.
    pub fn is_undecided(&self) -> bool {
        self.tasked && self.looked.is_none()
    }

    /// The calls ahead on the way, and how many of the legs [`Self::ahead`] lead to each.
    pub(super) fn calls_ahead(&self) -> (Vec<Call>, Vec<usize>) {
        let done = self.calls.len().saturating_sub(self.left);
        let calls = self.calls.iter().zip(&self.reached).skip(done);
        let ahead = calls.filter(|(_, reached)| **reached > self.gone);
        let ahead = ahead.map(|(call, reached)| (call.clone(), reached - self.gone));
        ahead.unzip()
    }

    /// Keeps when the train gets to the calls of [`calls_ahead`](Self::calls_ahead).
    pub(super) fn keep_arrivals(&mut self, arrivals: Vec<f64>) {
        let done = self.calls.len().saturating_sub(self.left);
        let reached = self.reached.iter().enumerate().skip(done);
        let ahead = reached.filter(|(_, reached)| **reached > self.gone);
        let mut kept = vec![None; self.calls.len()];
        for ((call, _), arrival) in ahead.zip(arrivals) {
            kept[call] = Some(arrival);
        }
        self.arrivals = kept;
    }

    /// When the train gets to the call with `left` still to make, that one among them.
    pub(super) fn arrival(&self, left: usize) -> Option<f64> {
        let call = self.calls.len().checked_sub(left)?;
        *self.arrivals.get(call)?
    }

    /// Finds the train on its way: the end that goes first and the other, each facing outwards.
    /// One that stands may set off the other way. False if it is off its way.
    fn locate(&mut self, [lead, tail]: [TrackFollower; 2], stands: bool) -> bool {
        let find = |place| self.ahead().iter().position(|leg| *leg == Leg::from(place));
        let on = find(lead).or_else(|| find(tail).filter(|_| stands));
        if let Some(on) = on {
            self.gone += on;
            return true;
        }
        let mut ahead = self.ahead().iter();
        ahead.any(|leg| [lead.ribbon, tail.ribbon].contains(&leg.ribbon))
    }

    /// How far a train with its `ends` facing outwards has to go along the way to `marker`,
    /// metres, where the driver is to call with `left` calls still to make, that one among them.
    pub fn metres_to(
        &self,
        graph: &TrackGraph,
        ends: [TrackFollower; 2],
        left: usize,
        marker: &[(Guid, f32, f32)],
    ) -> Option<f32> {
        let call = self.calls.len().checked_sub(left)?;
        let reached = *self.reached.get(call)?;
        // The call before can be at the same ribbon.
        let before = call.checked_sub(1).map_or(0, |before| self.reached[before]);
        let (on, train) = ends.into_iter().find_map(|end| {
            let on = self.ahead().iter().position(|leg| *leg == Leg::from(end))?;
            Some((self.gone + on, end.at))
        })?;
        let from = before.saturating_sub(1).max(on);
        let mut there = self.way.get(from..reached)?.iter();
        // Metres from where the leg is entered to the marker's near end, and the leg.
        let (legs, into) = there.by_ref().enumerate().find_map(|(legs, leg)| {
            let near = |&(ribbon, low, high): &(Guid, f32, f32)| {
                (ribbon == leg.ribbon).then(|| {
                    if leg.forward {
                        low
                    } else {
                        graph.length(ribbon).unwrap_or(high) - high
                    }
                })
            };
            let near = marker.iter().filter_map(near).reduce(f32::min)?;
            Some((legs, near))
        })?;
        let length = |leg: &Leg| graph.length(leg.ribbon).unwrap_or(0.0);
        let between: f32 = self.way[on..from + legs].iter().map(length).sum();
        let first = self.way[on];
        let gone = if first.forward {
            train
        } else {
            length(&first) - train
        };
        Some((between + into - gone).max(0.0))
    }

    /// Off a way that has to be kept to for `seconds` more.
    fn stray(&mut self, seconds: f64) -> Notice {
        let astray = self.astray.unwrap_or(0.0) + seconds;
        self.astray = Some(astray);
        if astray > ASTRAY {
            Notice::Lost
        } else {
            Notice::Astray((ASTRAY - astray) as u32)
        }
    }
}

impl RouteView {
    /// Sets the points for the driven train.
    pub(super) fn guide(&mut self, seconds: f64) {
        let Some(train) = &mut self.train else {
            return;
        };
        let roams = self.scenario.as_ref().is_none_or(|of| of.free_roam);
        train.guide.since += seconds;
        let due = train.guide.since >= EVERY;
        if due {
            train.guide.since = 0.0;
        }
        let task = self.task.as_ref().filter(|_| !roams);
        let Some(task) = task else {
            if due && roams {
                train.set_trailing();
            }
            return;
        };
        if !due {
            return;
        }
        let service = self.scenario.as_ref().and_then(|of| of.player.as_ref());
        let service = service.and_then(|player| player.driver.as_ref());
        train.guide.class = service.map_or(0, |driver| driver.service_class);
        train.guide.left = stops_of(task).count();
        let traffic = Traffic::of(train.guide.class);
        let notice = train.follow_way(task, traffic);
        let began = self.scenario.as_ref().map_or(0.0, |of| of.began);
        train.time_calls(self.clock - began);
        match notice {
            Some(Notice::Astray(left)) => self.popups.push(Popup {
                title: "Off path".to_owned(),
                paragraphs: vec![format!(
                    "The train has left its path. Game over in {left} seconds."
                )],
                left: Some(2.0 * EVERY),
                alert: true,
                ..Popup::default()
            }),
            Some(Notice::Lost) => {
                if let Some(drive) = &train.drive {
                    let text = "The train left its path and did not come back to it";
                    let state = drive.scenario();
                    state
                        .borrow_mut()
                        .end(Some("OffPath"), "Scenario failed", text);
                }
            }
            None => {}
        }
    }
}

impl Train {
    /// Sets the points a train would come to from behind, going on from either end.
    fn set_trailing(&mut self) {
        let mut wanted = Vec::new();
        for front in [true, false] {
            let place = self.stock.end(self.rails(), front);
            wanted.extend(trailing(&self.graph, place, ROAM));
        }
        wanted.retain(|(at, _)| !self.traffic.dispatcher.holds(*at));
        self.set_points(&wanted);
    }

    /// Follows the train along its way, finds another if it left it, and sets the points of it.
    fn follow_way(&mut self, task: &Task, traffic: Traffic) -> Option<Notice> {
        let ends = [true, false].map(|front| self.stock.end(self.rails(), front));
        let speed = self.signed_speed();
        let [lead, tail] = if speed < -STANDING {
            [ends[1], ends[0]]
        } else {
            ends
        };
        let stands = speed.abs() <= STANDING;
        let mut notice = None;
        if self.guide.locate([lead, tail], stands) {
            self.guide.astray = None;
        } else {
            let current = task.timetable.current();
            let keep = current.is_some_and(|(_, target, stage)| {
                target.keep_to_way && stage == Stage::Approaching
            });
            if keep && !self.guide.way.is_empty() {
                notice = Some(self.guide.stray(EVERY));
            } else {
                self.guide.astray = None;
                if self.guide.looked != Some(lead.into()) {
                    self.find_way(task, traffic, [lead, tail], stands);
                }
            }
        }
        let wanted = points_along(&self.graph, self.guide.ahead());
        let left_alone = |junction: usize| {
            let by_hand = self.guide.by_hand.get(junction).copied();
            // Another train has the use of them first.
            by_hand.unwrap_or(false) || self.traffic.dispatcher.goes_first(junction)
        };
        let wanted: Vec<_> = wanted
            .into_iter()
            .filter(|(at, _)| !left_alone(*at))
            .collect();
        self.set_points(&wanted);
        notice
    }

    /// Looks for the way by the places left of `task`. A train that stands can set off from
    /// either end.
    fn find_way(
        &mut self,
        task: &Task,
        traffic: Traffic,
        [lead, tail]: [TrackFollower; 2],
        stands: bool,
    ) {
        if self.guide.lines.is_empty() {
            self.guide.lines = line_uses(&self.graph, &self.properties, &self.rules);
        }
        let (calls, kept): (Vec<_>, Vec<_>) = stops_of(task).unzip();
        let stops = calls.iter().map(|call| Stop {
            ribbons: call.stretches.iter().map(|part| part.0).collect(),
            reversing: call.reversing,
        });
        let stops: Vec<_> = stops.collect();
        let router = Router {
            graph: &self.graph,
            lines: &self.guide.lines,
            traffic,
            electric: self.drive.as_ref().is_some_and(Drive::is_electric),
            length: self.stock.length(),
        };
        let starts = [lead, tail];
        let (way, reached) = router.way_by_stop(&starts[..if stands { 2 } else { 1 }], &stops);
        let length = self.stock.length();
        let mut turns = dispatcher::turns(&way, &reached, &calls, &self.graph, length);
        turns.retain(|turn| {
            // Turning round at a stop is part of the way to the next.
            let leads_to = reached.iter().position(|&count| count > turn.leg + 1);
            leads_to.is_some_and(|call| kept[call])
        });
        self.guide.turns = turns;
        self.guide.way = way;
        self.guide.reached = reached;
        self.guide.left = calls.len();
        self.guide.calls = calls;
        self.guide.arrivals.clear();
        self.guide.gone = 0;
        self.guide.looked = Some(lead.into());
    }

    /// How the driven train goes on along its way, as far as that is known.
    pub(super) fn journey(&self) -> Option<Journey> {
        let drive = self.drive.as_ref()?;
        let ends = [true, false].map(|front| self.stock.end(self.rails(), front));
        let (calls, reached) = self.guide.calls_ahead();
        let (performance, _) = drive.own_abilities();
        (!self.guide.ahead().is_empty()).then_some(Journey {
            calls,
            reached,
            ends,
            length: self.stock.length(),
            speed: drive.speed_of(None).abs() as f32,
            class: self.guide.class,
            performance,
        })
    }

    /// Moves each of these points to the first of the states listed for it, if it is in none of
    /// them. Not under a train.
    pub(super) fn set_points(&mut self, wanted: &[(usize, Vec<u8>)]) {
        let wrong = wanted.iter().filter(|(junction, states)| {
            let state = self.graph.state(*junction);
            state.is_some_and(|state| !states.contains(&state))
        });
        let wrong: Vec<_> = wrong.collect();
        if wrong.is_empty() {
            return;
        }
        let trails = std::iter::once(&self.stock).chain(&self.others);
        let trails: Vec<_> = trails.map(|stock| self.ribbons_under(stock)).collect();
        let occupied: HashSet<usize> = trails
            .iter()
            .flat_map(|trail| under(&self.graph, trail))
            .collect();
        let mut moved = false;
        for (junction, states) in wrong {
            let Some(&state) = states.first().filter(|_| !occupied.contains(junction)) else {
                continue;
            };
            if self.graph.set_state(*junction, state) {
                moved = true;
                if let Some(signals) = &mut self.signals {
                    signals.set_points(*junction, state);
                }
            }
        }
        if moved {
            self.line = None;
        }
    }

    /// The ribbons a train stands on, from its front.
    fn ribbons_under(&self, stock: &Stock) -> Vec<Guid> {
        let spans = stock.spans(self.rails());
        spans.into_iter().map(|(ribbon, ..)| ribbon).collect()
    }
}

/// The calls the driver still has to make, at the places that are on the track, and whether an
/// instruction has the driver keep to the way there.
fn stops_of(task: &Task) -> impl Iterator<Item = (Call, bool)> {
    task.timetable.places_left().filter_map(|(kind, target)| {
        let marker = task.timetable.marker(target);
        let place = Place {
            stretches: task.markers.get(&target.entity)?.clone(),
            wait: marker.wait,
            plain_length: marker.plain_length,
            portal: false,
        };
        let kept = kind.is_some() && target.keep_to_way;
        Some((dispatcher::call(kind, target, place), kept))
    })
}

/// The points a train on these ribbons, one after the other, stands over.
fn under(graph: &TrackGraph, ribbons: &[Guid]) -> Vec<usize> {
    let ends = [End::Start, End::Finish];
    let pairs = ribbons.windows(2).flat_map(|pair| {
        let from = ends.map(|end| (pair[0], end));
        from.into_iter()
            .flat_map(move |from| ends.map(|end| (from, (pair[1], end))))
    });
    pairs
        .filter_map(|(from, to)| Some(graph.joining(from, to)?.0))
        .collect()
}

/// The points met going on from `place` for `distance` metres as they are set, with the states
/// that lead on the way the train comes.
fn trailing(graph: &TrackGraph, place: TrackFollower, distance: f32) -> Vec<(usize, Vec<u8>)> {
    let mut found: Vec<(usize, Vec<u8>)> = Vec::new();
    let (mut ribbon, mut end) = match place.forward {
        true => (place.ribbon, End::Finish),
        false => (place.ribbon, End::Start),
    };
    let mut gone = 0.0;
    while gone < distance
        && let Some((next, entered)) = graph.next(ribbon, end)
    {
        if let Some((junction, states)) = graph.joining((ribbon, end), (next, entered)) {
            // Over the same points twice: the first time counts.
            if found.iter().any(|(known, _)| *known == junction) {
                if graph.state(junction).is_some_and(|s| !states.contains(&s)) {
                    break;
                }
            } else {
                found.push((junction, states));
            }
        }
        gone += graph.length(next).unwrap_or(distance).max(0.01);
        ribbon = next;
        end = match entered {
            End::Start => End::Finish,
            End::Finish => End::Start,
        };
    }
    found
}

/// What each ribbon is for.
pub(super) fn line_uses(
    graph: &TrackGraph,
    properties: &Properties,
    rules: &Rules,
) -> HashMap<Guid, LineUse> {
    let uses = properties.iter().filter_map(|(&ribbon, list)| {
        let rule = list.iter().find_map(|property| match &property.kind {
            PropertyKind::TrackRule(Some(id)) => rules.get(id),
            _ => None,
        });
        Some((ribbon, LineUse::new(graph.length(ribbon)?, list, rule)))
    });
    uses.collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use world::{Connection, Junction, Network, Node, Ribbon};

    fn id(number: u64) -> Guid {
        Guid([number, 0])
    }

    /// A main line of ribbons 1, 2 and 3, 100 m each, with branches 4 and 5 joining it from
    /// behind a train that goes up:
    ///
    /// ```text
    /// ── 1 ──┬── 2 ──┬── 3 ──
    ///    4 ──┘   5 ──┘
    /// ```
    fn graph() -> TrackGraph {
        let ribbons = (1..=5).map(|number| Ribbon {
            id: id(number),
            length: 100.0,
            heights: vec![],
            properties: vec![],
            curves: vec![],
            superelevated: false,
            one_way: None,
            edits: 0,
        });
        let node = |toe, straight, branch, junction| Node {
            connections: [
                (toe, End::Start),
                (straight, End::Finish),
                (branch, End::Finish),
            ]
            .map(|(number, end)| Connection {
                ribbon: id(number),
                end,
            })
            .to_vec(),
            junction: Some((junction, 0)),
        };
        let points = Junction {
            kind: "cTurnoutPattern".into(),
            state: "straightOnState".into(),
            manual: false,
            transition_time: 0.0,
            entities: vec![],
        };
        TrackGraph::new(&Network {
            ribbons: ribbons.collect(),
            nodes: vec![node(2, 1, 4, 0), node(3, 2, 5, 1)],
            junctions: vec![points.clone(), points],
        })
    }

    fn at(number: u64, forward: bool) -> TrackFollower {
        TrackFollower {
            ribbon: id(number),
            at: 50.0,
            forward,
        }
    }

    #[test]
    fn free_roam_sets_the_points_met_from_behind() {
        let graph = graph();
        let from_branch = trailing(&graph, at(4, true), ROAM);
        assert_eq!(from_branch, [(0, vec![1]), (1, vec![0])]);
        // The second points are out of reach, and those met from the toe stay as they are.
        assert_eq!(trailing(&graph, at(4, true), 50.0), [(0, vec![1])]);
        assert_eq!(
            trailing(&graph, at(3, false), ROAM),
            [(1, vec![0]), (0, vec![0])]
        );
    }

    #[test]
    fn points_between_two_ribbons_of_a_train_are_under_it() {
        let graph = graph();
        assert_eq!(under(&graph, &[id(3), id(2), id(4)]), [1, 0]);
        assert_eq!(under(&graph, &[id(2)]), [] as [usize; 0]);
    }

    #[test]
    fn a_train_is_found_on_its_way_by_the_end_that_goes_first() {
        let legs = [(1, true), (2, true), (2, false), (4, false)];
        let mut guide = Guide {
            way: legs.map(|(ribbon, up)| Leg::from(at(ribbon, up))).to_vec(),
            ..Guide::default()
        };
        assert!(guide.locate([at(2, true), at(1, false)], false));
        assert_eq!(guide.gone, 1);
        // It stands, about to go back the way it came.
        assert!(guide.locate([at(3, true), at(2, false)], true));
        assert_eq!(guide.gone, 2);
        // Its front is still on the way it goes back by.
        assert!(guide.locate([at(1, false), at(2, true)], false));
        assert_eq!(guide.gone, 2);
        assert!(!guide.locate([at(5, false), at(3, true)], false));
    }

    #[test]
    fn calls_made_or_behind_the_train_are_not_ahead() {
        let call = |speed| Call {
            speed,
            ..Call::default()
        };
        let mut guide = Guide {
            calls: vec![call(1.0), call(2.0), call(3.0)],
            // The last cannot be reached.
            reached: vec![2, 5],
            left: 3,
            ..Guide::default()
        };
        assert_eq!(
            guide.calls_ahead(),
            (vec![call(1.0), call(2.0)], vec![2, 5])
        );
        guide.gone = 1;
        guide.left = 2;
        assert_eq!(guide.calls_ahead(), (vec![call(2.0)], vec![4]));
        guide.gone = 5;
        assert_eq!(guide.calls_ahead(), (vec![], vec![]));
    }

    #[test]
    fn a_call_is_as_far_as_the_way_there_is_long() {
        let graph = graph();
        let ends = [at(1, true), at(1, false)];
        // Up to the end of 3, then back to 1.
        let legs = [
            (1, true),
            (2, true),
            (3, true),
            (3, false),
            (2, false),
            (1, false),
        ];
        let mut guide = Guide {
            way: legs.map(|(ribbon, up)| Leg::from(at(ribbon, up))).to_vec(),
            calls: vec![Call::default(); 4],
            // The last cannot be reached.
            reached: vec![2, 3, 6],
            ..Guide::default()
        };
        let on = |ribbon| [(id(ribbon), 20.0, 30.0)];
        let far =
            |guide: &Guide, ends, left, ribbon| guide.metres_to(&graph, ends, left, &on(ribbon));
        assert_eq!(far(&guide, ends, 4, 2), Some(70.0));
        assert_eq!(far(&guide, ends, 3, 3), Some(170.0));
        assert_eq!(far(&guide, ends, 2, 1), Some(50.0 + 400.0 + 70.0));
        assert_eq!(far(&guide, ends, 1, 1), None);
        // Off the way.
        assert_eq!(far(&guide, [at(4, true), at(4, false)], 4, 2), None);
        guide.gone = 3;
        assert_eq!(far(&guide, [at(2, false), at(2, true)], 2, 1), Some(120.0));
    }

    #[test]
    fn a_minute_off_a_way_to_keep_to_is_too_long() {
        let mut guide = Guide::default();
        assert_eq!(guide.stray(1.0), Notice::Astray(59));
        assert_eq!(guide.stray(59.0), Notice::Astray(0));
        assert_eq!(guide.stray(1.0), Notice::Lost);
    }
}

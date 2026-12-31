//! The track a train keeps others off: what it stands on, and what it may go on to.

use std::collections::HashSet;

use world::{End, TrackGraph};

use crate::Stretch;

/// Track no other train may come onto.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Holds {
    pub stretches: Vec<Stretch>,
    /// The places where lines meet that it holds.
    pub meetings: HashSet<usize>,
}

impl Holds {
    /// What a train standing on these stretches holds.
    pub fn under(graph: &TrackGraph, stretches: &[Stretch]) -> Self {
        let ends = [End::Start, End::Finish];
        // Pieces of one ribbon cross nothing: its ends may be far off.
        let pairs = stretches.windows(2).filter(|pair| pair[0].0 != pair[1].0);
        let meetings = pairs.filter_map(|pair| {
            let places = ends.map(|end| graph.meeting_at(pair[0].0, end));
            let next = ends.map(|end| graph.meeting_at(pair[1].0, end));
            places
                .into_iter()
                .flatten()
                .find(|at| next.contains(&Some(*at)))
        });
        Self {
            stretches: stretches.to_vec(),
            meetings: meetings.collect(),
        }
    }

    pub fn clashes(&self, other: &Self) -> bool {
        !self.meetings.is_disjoint(&other.meetings)
            || self.stretches.iter().any(|&(ribbon, from, to)| {
                let mut theirs = other.stretches.iter();
                theirs.any(|&(other, start, end)| ribbon == other && from < end && to > start)
            })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::collections::HashMap;
    use world::{Connection, Guid, Junction, LineUse, Network, Node, Ribbon};

    use crate::{Call, Track};

    fn id(number: u64) -> Guid {
        Guid([number, 0])
    }

    /// Ribbons of 1000 m, numbered from 1, joined by `nodes`: the toe, then the branches of points.
    fn track(count: u64, nodes: &[&[(u64, End)]]) -> (TrackGraph, Track) {
        let ribbons = (1..=count).map(|number| Ribbon {
            id: id(number),
            length: 1000.0,
            heights: vec![],
            properties: vec![],
            curves: vec![],
            superelevated: false,
            one_way: None,
            edits: 0,
        });
        let mut junctions = Vec::new();
        let nodes = nodes.iter().map(|ends| {
            let connections = ends.iter().map(|&(number, end)| Connection {
                ribbon: id(number),
                end,
            });
            let junction = (ends.len() > 2).then(|| {
                junctions.push(Junction {
                    kind: "cTurnoutPattern".into(),
                    state: "straightOnState".into(),
                    manual: false,
                    transition_time: 0.0,
                    entities: vec![],
                });
                (junctions.len() - 1, 0)
            });
            Node {
                connections: connections.collect(),
                junction,
            }
        });
        let nodes = nodes.collect();
        let graph = TrackGraph::new(&Network {
            ribbons: ribbons.collect(),
            nodes,
            junctions,
        });
        let line = |number| LineUse {
            limit: if number == 2 { 20 } else { 60 },
            passenger: true,
            freight: true,
            electrified: true,
        };
        let lines = (1..=count).map(|number| (id(number), line(number)));
        // A signal each way, 100 m before the end.
        let signals = (1..=count).map(|number| (id(number), vec![(900.0, true), (100.0, false)]));
        let track = Track {
            lines: lines.collect(),
            signals: signals.collect::<HashMap<_, _>>(),
            ..Track::default()
        };
        (graph, track)
    }

    /// Ribbons 1 to 4 one after the other.
    pub(crate) fn line() -> (TrackGraph, Track) {
        let node = |number| [(number, End::Finish), (number + 1, End::Start)];
        track(4, &[&node(1), &node(2), &node(3)])
    }

    /// ```text
    ///  1 ──┬── 2 ──┬── 4
    ///      └── 3 ──┘
    /// ```
    pub(crate) fn loop_line() -> (TrackGraph, Track) {
        let near = [(1, End::Finish), (2, End::Start), (3, End::Start)];
        let far = [(4, End::Start), (2, End::Finish), (3, End::Finish)];
        track(4, &[&near, &far])
    }

    /// Standing on this stretch of a ribbon.
    pub(crate) fn call(ribbon: u64, from: f32, to: f32) -> Call {
        Call {
            stretches: vec![(id(ribbon), from, to)],
            performance: 1.0,
            stay: 20.0,
            ..Call::default()
        }
    }

    #[test]
    fn trains_clash_on_the_same_track_and_the_same_points() {
        let (graph, _) = loop_line();
        let main = Holds::under(&graph, &[(id(1), 950.0, 1000.0), (id(2), 0.0, 50.0)]);
        assert_eq!(main.meetings.len(), 1);
        // In two pieces of one ribbon, well short of the points at its end.
        let pieces = [(id(1), 100.0, 110.0), (id(1), 110.0, 120.0)];
        assert!(Holds::under(&graph, &pieces).meetings.is_empty());
        let near = Holds::under(&graph, &[(id(1), 800.0, 940.0)]);
        assert!(!main.clashes(&near));
        assert!(main.clashes(&Holds::under(&graph, &[(id(1), 800.0, 960.0)])));
        // Another branch of the same points.
        let turning = Holds {
            stretches: vec![(id(3), 0.0, 10.0)],
            meetings: main.meetings.clone(),
        };
        assert!(main.clashes(&turning));
    }
}

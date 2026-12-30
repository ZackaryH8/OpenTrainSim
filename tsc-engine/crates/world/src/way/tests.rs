//! Ways through a small station with a loop and a siding.

use super::*;
use crate::{Connection, Junction, Network, Node, Ribbon};

/// Main line 1 → 2 → 3 and a loop 4 beside 2, with points at both ends, and siding 5 that
/// leaves the main line 3 backwards by points 2:
///
/// ```text
///        ┌── 4 ──┐
/// ── 1 ──┴── 2 ──┴── 3 ──┬── 6 ──
///                   5 ───┘
/// ```
fn network(lengths: [f32; 6]) -> Network {
    let ribbons = (1u64..).zip(lengths);
    let ribbons = ribbons.map(|(id, length)| Ribbon {
        id: Guid([id, 0]),
        length,
        heights: vec![],
        properties: vec![],
        curves: vec![],
        superelevated: false,
        one_way: None,
    });
    let node = |ends: [(u64, End); 3], junction| Node {
        connections: ends
            .map(|(id, end)| Connection {
                ribbon: Guid([id, 0]),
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
    use End::{Finish, Start};
    Network {
        ribbons: ribbons.collect(),
        nodes: vec![
            node([(1, Finish), (2, Start), (4, Start)], 0),
            node([(3, Start), (2, Finish), (4, Finish)], 1),
            node([(6, Start), (3, Finish), (5, Finish)], 2),
        ],
        junctions: vec![points.clone(), points.clone(), points],
    }
}

fn line(limit: i32) -> LineUse {
    LineUse {
        limit,
        passenger: true,
        freight: true,
        electrified: true,
    }
}

fn stop(id: u64, reversing: bool) -> Stop {
    Stop {
        ribbons: vec![Guid([id, 0])],
        reversing,
    }
}

fn at(id: u64, forward: bool) -> TrackFollower {
    TrackFollower {
        ribbon: Guid([id, 0]),
        at: 50.0,
        forward,
    }
}

/// The ribbons of a way, negative where they are gone over towards their start.
fn ids(way: &[Leg]) -> Vec<i64> {
    let id = |leg: &Leg| leg.ribbon.0[0] as i64 * if leg.forward { 1 } else { -1 };
    way.iter().map(id).collect()
}

fn route(
    network: &Network,
    lines: &HashMap<Guid, LineUse>,
    traffic: Traffic,
    starts: &[TrackFollower],
    stops: &[Stop],
) -> Vec<i64> {
    let router = Router {
        graph: &TrackGraph::new(network),
        lines,
        traffic,
        electric: true,
        length: 100.0,
    };
    ids(&router.way(starts, stops))
}

#[test]
fn the_shorter_way_is_taken_unless_it_is_much_slower() {
    let network = network([100.0, 100.0, 100.0, 104.0, 100.0, 100.0]);
    let passenger = |lines: &HashMap<Guid, LineUse>| {
        let starts = [at(1, true)];
        route(
            &network,
            lines,
            Traffic::Passenger,
            &starts,
            &[stop(3, false)],
        )
    };
    let mut lines: HashMap<_, _> = (1..=6).map(|id| (Guid([id, 0]), line(60))).collect();
    assert_eq!(passenger(&lines), [1, 2, 3]);
    lines.insert(Guid([2, 0]), line(20));
    assert_eq!(passenger(&lines), [1, 4, 3]);
    // Freight keeps to the slow line.
    let starts = [at(1, true)];
    let freight = route(
        &network,
        &lines,
        Traffic::Freight,
        &starts,
        &[stop(3, false)],
    );
    assert_eq!(freight, [1, 2, 3]);
}

#[test]
fn closed_lines_are_not_used() {
    let mut network = network([100.0; 6]);
    let starts = [at(1, true)];
    let way = |network: &Network, lines: &HashMap<_, _>| {
        route(
            network,
            lines,
            Traffic::Passenger,
            &starts,
            &[stop(3, false)],
        )
    };
    let freight_only = LineUse {
        passenger: false,
        ..line(60)
    };
    let lines = HashMap::from([(Guid([2, 0]), freight_only)]);
    assert_eq!(way(&network, &lines), [1, 4, 3]);
    let unwired = LineUse {
        electrified: false,
        ..line(60)
    };
    let lines = HashMap::from([(Guid([2, 0]), unwired)]);
    assert_eq!(way(&network, &lines), [1, 4, 3]);
    // One way, against the train.
    network.ribbons[1].one_way = Some(false);
    assert_eq!(way(&network, &HashMap::new()), [1, 4, 3]);
    network.ribbons[3].one_way = Some(false);
    assert_eq!(way(&network, &HashMap::new()), [0i64; 0]);
}

#[test]
fn a_train_turns_round_only_where_it_may() {
    let network = network([100.0, 100.0, 100.0, 100.0, 100.0, 150.0]);
    let none = HashMap::new();
    let way = |starts: &[TrackFollower], stops: &[Stop]| {
        route(&network, &none, Traffic::Other, starts, stops)
    };
    // Siding 5 is only reached by going past the points onto 6 and back.
    assert_eq!(way(&[at(3, true)], &[stop(5, false)]), [0i64; 0]);
    assert_eq!(way(&[at(3, true)], &[stop(5, true)]), [3, 6, -6, -5]);
    // At a stop it always may.
    let stops = [stop(6, false), stop(5, false)];
    assert_eq!(way(&[at(3, true)], &stops), [3, 6, -6, -5]);
    // Either end of the train can go first.
    let ends = [at(6, true), at(6, false)];
    assert_eq!(way(&ends, &[stop(1, false)]), [-6, -3, -2, -1]);
}

#[test]
fn there_must_be_room_to_turn_round() {
    // 120 m beyond the points is too little for a train of 100 m.
    let network = network([100.0, 100.0, 100.0, 100.0, 100.0, 120.0]);
    let stops = [stop(5, true)];
    let starts = [at(3, true)];
    let way = route(&network, &HashMap::new(), Traffic::Other, &starts, &stops);
    assert_eq!(way, [0i64; 0]);
}

#[test]
fn points_are_set_for_the_first_time_they_are_needed() {
    let network = network([100.0, 100.0, 100.0, 100.0, 100.0, 150.0]);
    let graph = TrackGraph::new(&network);
    let way = |ids: &[i64]| -> Vec<Leg> {
        let leg = |&id: &i64| Leg {
            ribbon: Guid([id.unsigned_abs(), 0]),
            forward: id > 0,
        };
        ids.iter().map(leg).collect()
    };
    let along = points_along(&graph, &way(&[1, 4, 3, 6, -6, -5]));
    // Out to the loop, in from it, then straight on over the points of the siding.
    assert_eq!(along, [(0, vec![1]), (1, vec![1]), (2, vec![0])]);
    let along = points_along(&graph, &way(&[-6, -5]));
    assert_eq!(along, [(2, vec![1])]);
}

#[test]
fn a_slip_is_set_for_both_its_sides() {
    let ends = |ids: [u64; 3]| {
        let connection = |id| Connection {
            ribbon: Guid([id, 0]),
            end: if id < 3 { End::Finish } else { End::Start },
        };
        ids.map(connection).to_vec()
    };
    // 1 is one way into the slip and 5 out of it, by the slipping curve 4.
    let mut other = ends([5, 3, 4]);
    other[1].end = End::Finish;
    other[2].end = End::Finish;
    let mut network = network([10.0; 6]);
    network.nodes = vec![
        Node {
            connections: ends([1, 3, 4]),
            junction: Some((0, 0)),
        },
        Node {
            connections: other,
            junction: Some((0, 1)),
        },
    ];
    network.junctions.truncate(1);
    network.junctions[0].kind = "cSingleSlipPattern".into();
    let graph = TrackGraph::new(&network);
    let leg = |id| Leg {
        ribbon: Guid([id, 0]),
        forward: true,
    };
    assert_eq!(points_along(&graph, &[1, 4, 5].map(leg)), [(0, vec![0])]);
    assert_eq!(points_along(&graph, &[1, 3, 5].map(leg)), [(0, vec![1, 2])]);
}

#[test]
fn what_a_line_is_for_comes_from_the_track_and_its_rules() {
    let property = |from, to, kind| Property { from, to, kind };
    let limit = |from, to, primary| {
        let kind = PropertyKind::SpeedLimit {
            primary,
            secondary: 5,
        };
        property(from, to, kind)
    };
    let rules = TrackRules {
        primary: 30,
        line: LineType::Freight,
        electrified: false,
        ..TrackRules::default()
    };
    // Limits all along: the default does not count, though the type and wires do.
    let laid = [limit(0.0, 60.0, 50), limit(60.2, 100.0, 40)];
    let line = LineUse::new(100.0, &laid, Some(&rules));
    let wanted = LineUse {
        limit: 40,
        passenger: false,
        freight: true,
        electrified: false,
    };
    assert_eq!(line, wanted);
    // With a gap it does.
    let laid = [limit(0.0, 50.0, 50), limit(60.0, 100.0, 40)];
    assert_eq!(LineUse::new(100.0, &laid, Some(&rules)).limit, 30);
    let laid = [
        property(0.0, 100.0, PropertyKind::LineType("Passenger".into())),
        property(
            0.0,
            100.0,
            PropertyKind::Electrification("ThirdRail".into()),
        ),
    ];
    let line = LineUse::new(100.0, &laid, Some(&rules));
    assert!(line.passenger && !line.freight && line.electrified);
    // No rule: open to all.
    let free = LineUse::new(100.0, &[], None);
    assert!(free.passenger && free.freight && free.electrified);
}

#[test]
fn service_classes_are_passenger_freight_or_neither() {
    let of = [0, 1, 2, 3, 4, 9, 10].map(Traffic::of);
    use Traffic::{Freight, Other, Passenger};
    let wanted = [
        Other, Other, Passenger, Passenger, Freight, Freight, Passenger,
    ];
    assert_eq!(of, wanted);
}

#[test]
fn a_turn_round_is_where_the_way_goes_back_on_a_ribbon() {
    let network = network([100.0, 100.0, 100.0, 100.0, 100.0, 150.0]);
    let router = Router {
        graph: &TrackGraph::new(&network),
        lines: &HashMap::new(),
        traffic: Traffic::Other,
        electric: true,
        length: 100.0,
    };
    // Along 3 and 6 to the end of 6, then back over 6 and 5.
    let way = router.way(&[at(3, true)], &[stop(5, true)]);
    assert_eq!(ids(&way), [3, 6, -6, -5]);
    assert_eq!(
        turns(&way),
        [Leg {
            ribbon: Guid([6, 0]),
            forward: true
        }]
    );
    // A way that does not turn round has none.
    let way = router.way(&[at(3, true)], &[stop(6, false)]);
    assert_eq!(turns(&way), []);
}

//! Tests of trains meeting, joining and being cut, on a straight of two ribbons end to end.

use super::*;

const NEAR_END: Guid = Guid([1, 0]);
const FAR_END: Guid = Guid([2, 0]);
/// Each ribbon's length, metres.
const RIBBON: f32 = 500.0;

fn ribbon(id: Guid) -> world::Ribbon {
    world::Ribbon {
        id,
        length: RIBBON,
        heights: vec![],
        properties: vec![],
        curves: vec![],
        superelevated: false,
        one_way: None,
        edits: 0,
    }
}

/// `NEAR_END` leads on to `FAR_END`.
fn graph() -> TrackGraph {
    let connect = |ribbon, end| world::Connection { ribbon, end };
    TrackGraph::new(&world::Network {
        ribbons: vec![ribbon(NEAR_END), ribbon(FAR_END)],
        nodes: vec![world::Node {
            connections: vec![
                connect(NEAR_END, world::End::Finish),
                connect(FAR_END, world::End::Start),
            ],
            junction: None,
        }],
        ..Default::default()
    })
}

fn at(metres: f32, forward: bool) -> TrackFollower {
    let (ribbon, at) = if metres <= RIBBON {
        (NEAR_END, metres)
    } else {
        (FAR_END, metres - RIBBON)
    };
    TrackFollower {
        ribbon,
        at,
        forward,
    }
}

/// Metres along the straight.
fn along(place: TrackFollower) -> f32 {
    place.at + if place.ribbon == FAR_END { RIBBON } else { 0.0 }
}

/// A car whose model's origin is a metre ahead of its middle.
fn car(length: f32) -> TrainCar {
    TrainCar {
        length,
        closed: [0.0, -1.0],
        ..TrainCar::default()
    }
}

fn stock(front: f32, forward: bool, lengths: &[f32], rails: Rails) -> Stock {
    let follower = at(front, forward);
    let mut stock = Stock {
        service: String::new(),
        class: 0,
        order: None,
        number: 0,
        cars: lengths.iter().map(|&length| car(length)).collect(),
        follower,
        trail: vec![follower.ribbon],
        ends: [follower; 2],
        awake: true,
    };
    stock.measure();
    stock.ends = [true, false].map(|front| stock.end(rails, front));
    stock
}

fn lengths(stock: &Stock) -> Vec<f32> {
    stock.cars.iter().map(|car| car.length).collect()
}

/// Where each car's origin is along the straight.
fn origins(stock: &Stock, rails: Rails) -> Vec<f32> {
    let cars = stock.cars.iter();
    cars.map(|car| along(stock.back(rails, car.origin)).round())
        .collect()
}

#[test]
fn ends_that_face_each_other_touch() {
    let (graph, shapes) = (graph(), Shapes::default());
    let rails = Rails {
        graph: &graph,
        shapes: &shapes,
    };
    let own = stock(499.8, true, &[20.0], rails);
    // Over the joint between the ribbons, with its back to this one.
    let ahead = stock(530.3, true, &[30.0], rails);
    let near = [
        (4, true, ahead.ends[0]),
        (4, false, ahead.ends[1]),
        (5, true, at(499.9, true)),
    ];
    let found = touching(&graph, own.follower, |id| own.trail.contains(&id), &near);
    let ((other, front), gap) = found.unwrap();
    assert_eq!((other, front), (4, false));
    assert!((gap - 0.5).abs() < 0.01, "{gap}");
    // One it has run into is a gap below 0.
    let into = [(4, true, at(498.0, false))];
    let found = touching(&graph, own.follower, |id| own.trail.contains(&id), &into);
    assert!((found.unwrap().1 + 1.8).abs() < 0.01, "{found:?}");
    // Too far off.
    let off = [(4, true, at(502.0, false))];
    let found = touching(&graph, own.follower, |id| own.trail.contains(&id), &off);
    assert!(found.is_none());
}

/// However two trains meet, no car moves, and they are counted from the front of the new train.
#[test]
fn joined_cars_stay_where_they_are() {
    let (graph, shapes) = (graph(), Shapes::default());
    let rails = Rails {
        graph: &graph,
        shapes: &shapes,
    };
    // The trains stand at 440 to 500 and 500 to 550, each either way round.
    for (own_forward, other_forward) in [(true, true), (true, false), (false, true), (false, false)]
    {
        for own_first in [true, false] {
            let place = |first: bool, forward: bool, lengths: &[f32]| {
                let long: f32 = lengths.iter().sum();
                let from = if first { RIBBON - long } else { RIBBON };
                let front = if forward { from + long } else { from };
                stock(front, forward, lengths, rails)
            };
            let mut own = place(own_first, own_forward, &[20.0, 40.0]);
            let other = place(!own_first, other_forward, &[15.0, 35.0]);
            let mut before = origins(&own, rails);
            before.extend(origins(&other, rails));
            before.sort_by(f32::total_cmp);

            let join = Join::of(own_first == own_forward, own_first != other_forward);
            own.join(other, join, 0.0, rails);

            let case = (own_forward, other_forward, own_first);
            assert_eq!(own.cars.len(), 4, "{case:?}");
            assert!((own.length() - 110.0).abs() < 0.01, "{case:?}");
            let after = origins(&own, rails);
            let falls = after.windows(2).all(|pair| pair[0] > pair[1]);
            let rises = after.windows(2).all(|pair| pair[0] < pair[1]);
            assert!(falls || rises, "{case:?}: {after:?}");
            let mut after = after;
            after.sort_by(f32::total_cmp);
            assert_eq!(after, before, "{case:?}");
        }
    }
}

#[test]
fn a_cut_leaves_both_parts_standing() {
    let (graph, shapes) = (graph(), Shapes::default());
    let rails = Rails {
        graph: &graph,
        shapes: &shapes,
    };
    for keep_ahead in [true, false] {
        let mut train = stock(520.0, true, &[10.0, 20.0, 30.0], rails);
        train.trail = vec![NEAR_END, FAR_END];
        let before = origins(&train, rails);
        let other = train.cut(1, keep_ahead, 7, rails);
        assert_eq!(other.number, 7);
        let (ahead, behind) = if keep_ahead {
            (&train, &other)
        } else {
            (&other, &train)
        };
        assert_eq!(lengths(ahead), [10.0]);
        assert_eq!(lengths(behind), [20.0, 30.0]);
        assert_eq!(along(ahead.follower), 520.0);
        assert_eq!(along(behind.follower), 510.0);
        assert_eq!(origins(ahead, rails), before[..1]);
        assert_eq!(origins(behind, rails), before[1..]);
        // The front car is clear of the first ribbon.
        assert_eq!(ahead.trail, [FAR_END]);
        assert_eq!(behind.trail, [NEAR_END, FAR_END]);
    }
}

#[test]
fn vehicles_side_by_side_do_not_meet() {
    let standing = |x: f64, z: f64, turned: f32| {
        let mut car = car(20.0);
        car.gear.collision = [0.0, 3.0, 20.0];
        car.place = Some(Placement {
            position: DVec3::new(x, 0.0, z),
            axes: Mat3::from_rotation_y(turned),
            palettes: [0; 2],
        });
        car
    };
    let one = standing(0.0, 0.0, 0.0);
    // The next track, and the next vehicle in the train.
    assert!(!boxes_meet(&one, &standing(3.4, 5.0, 0.0)));
    assert!(!boxes_meet(&one, &standing(0.0, 20.0, 0.0)));
    // Tracks running together, and one across the other.
    assert!(boxes_meet(&one, &standing(2.0, 12.0, 0.1)));
    assert!(boxes_meet(&one, &standing(5.0, 0.0, 1.57)));
    // One that has no place meets nothing.
    assert!(!boxes_meet(&one, &car(20.0)));
}

use world::{Connection, CurveShape, Position};

use super::*;

fn straight(length: f32) -> Curve {
    Curve {
        start: Position {
            tile: [0, 0],
            offset: [100.0, 200.0],
        },
        direction: [0.0, 1.0],
        length,
        shape: CurveShape::Straight,
    }
}

#[test]
fn straight_lines_need_two_points() {
    let line = Line::new(&[straight(500.0)]).unwrap();
    assert_eq!(
        line.points(50.0, 0.0, 0.1),
        [[100.0, 200.0], [100.0, 250.0]]
    );
    assert_eq!(line.middle, [100.0, 450.0]);
    let bend = Curve {
        shape: CurveShape::Arc {
            curvature: 0.002,
            sign: 1.0,
        },
        ..straight(300.0)
    };
    let line = Line::new(&[bend]).unwrap();
    assert!(line.points(0.0, 300.0, 0.01).len() > line.points(0.0, 300.0, 1.0).len());
    assert!(Line::new(&[]).is_none());
    assert!(Line::new(&[straight(f32::NAN)]).is_none());
}

#[test]
fn tunnel_ends_point_out_of_the_tunnel() {
    // The track leaves the tunnel to the north.
    assert_eq!(
        wings([0.0, 0.0], [0.0, 1.0]),
        [
            [[-1.5, 0.0], [-5.5, 0.0], [-5.5, 2.0]],
            [[1.5, 0.0], [5.5, 0.0], [5.5, 2.0]]
        ]
    );
}

fn node(connections: &[(u64, End)]) -> Node {
    Node {
        connections: connections
            .iter()
            .map(|&(id, end)| Connection {
                ribbon: Guid([id, 0]),
                end,
            })
            .collect(),
        junction: Some((0, 0)),
    }
}

#[test]
fn turnouts_show_the_leg_they_lead_to() {
    let toe = node(&[(1, End::Finish), (2, End::Start), (3, End::Finish)]);
    let ways = ways("cTurnoutPattern", 0, &toe, |_| None).unwrap();
    assert_eq!(
        ways[1],
        [Leg {
            ribbon: Guid([3, 0]),
            end: End::Finish,
            metres: 50.0
        }]
    );
    assert_eq!(ways.len(), 2);
}

#[test]
fn slips_show_every_ribbon_of_the_way() {
    let first = node(&[(1, End::Start), (2, End::Start), (3, End::Start)]);
    let second = node(&[(4, End::Start), (5, End::Start), (3, End::Finish)]);
    let middle = node(&[
        (2, End::Finish),
        (6, End::Start),
        (5, End::Finish),
        (7, End::Start),
    ]);
    let part = |number| [&first, &second, &middle].get(number as usize).copied();
    let found = ways("cSingleSlipPattern", 0, &first, part).unwrap();
    assert_eq!(found.len(), 3);
    assert_eq!((found[0].len(), found[1].len()), (1, 4));
    assert_eq!((found[0][0].end, found[0][0].metres), (End::Finish, 40.0));
    // The middle has no points, and crossings none at all.
    assert!(ways("cSingleSlipPattern", 2, &middle, part).is_none());
    assert!(ways("cCrossingPattern", 0, &middle, part).is_none());
}

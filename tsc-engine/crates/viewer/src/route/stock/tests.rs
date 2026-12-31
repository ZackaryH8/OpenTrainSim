//! Tests of `stock`.

use super::*;
use world::{CurveShape, Network, Position, Property, Ribbon};

#[test]
fn a_car_leans_into_a_bend_whichever_way_it_faces() {
    let id = BlueprintId {
        provider: "P".into(),
        product: "Q".into(),
        path: "rules.xml".into(),
    };
    let ribbon = Guid([1, 0]);
    let network = Network {
        ribbons: vec![Ribbon {
            id: ribbon,
            length: 100.0,
            heights: vec![],
            properties: vec![Property {
                from: 0.0,
                to: 100.0,
                kind: PropertyKind::TrackRule(Some(id)),
            }],
            curves: vec![],
            superelevated: true,
            one_way: None,
            edits: 0,
        }],
        ..Network::default()
    };
    let mut graph = TrackGraph::new(&network);
    graph.bank(&network, |_| {
        Some(world::Cant {
            max: 0.1,
            per_curvature: 50.0,
        })
    });
    // A bend to the right going up the ribbon.
    let curve = world::Curve {
        start: Position {
            tile: [0; 2],
            offset: [0.0; 2],
        },
        direction: [0.0, 1.0],
        length: 100.0,
        shape: CurveShape::Arc {
            curvature: 0.001,
            sign: 1.0,
        },
    };
    let shapes = Shapes::from([(ribbon, (vec![curve], Vec::new()))]);
    let rails = Rails {
        graph: &graph,
        shapes: &shapes,
    };
    let roll = |forward, flipped| {
        let under = TrackFollower {
            ribbon,
            at: 50.0,
            forward,
        };
        lean(rails, &under, flipped)
    };
    // Negative leans right: into the bend for a car going up, out of it for none.
    assert_eq!([roll(true, false), roll(false, true)], [-0.05; 2]);
    assert_eq!([roll(false, false), roll(true, true)], [0.05; 2]);
}

#[test]
fn placing_cars_again_leaves_them_drawn_between_steps() {
    // The lettering does this while a frame is drawn, after the camera has been placed.
    let ribbon = Guid([1, 0]);
    let graph = TrackGraph::new(&Network {
        ribbons: vec![Ribbon {
            id: ribbon,
            length: 100.0,
            heights: vec![],
            properties: vec![],
            curves: vec![],
            superelevated: false,
            one_way: None,
            edits: 0,
        }],
        ..Network::default()
    });
    let curve = world::Curve {
        start: Position {
            tile: [0; 2],
            offset: [0.0; 2],
        },
        direction: [0.0, 1.0],
        length: 100.0,
        shape: CurveShape::Straight,
    };
    let shapes = Shapes::from([(ribbon, (vec![curve], Vec::new()))]);
    let rails = Rails {
        graph: &graph,
        shapes: &shapes,
    };
    let follower = TrackFollower {
        ribbon,
        at: 50.0,
        forward: true,
    };
    let mut stock = Stock {
        service: String::new(),
        class: 0,
        order: None,
        number: 0,
        cars: vec![TrainCar::default()],
        follower,
        trail: vec![ribbon],
        ends: [follower; 2],
        awake: true,
    };
    let rough = Unevenness {
        properties: &Default::default(),
        rules: &Default::default(),
        origin: Default::default(),
    };
    let mut placed = |between| {
        stock.cars[0].between = between;
        stock.place_cars(rails, rough);
        stock.cars[0].place.expect("the car is on the track")
    };
    let now = placed(None);
    let was = Placement {
        position: now.position - DVec3::Z * 0.4,
        ..now
    };
    let drawn = placed(Some(crate::camera::Step {
        was,
        now,
        share: 0.5,
    }));
    assert!((now.position.z - drawn.position.z - 0.2).abs() < 1e-6);
}

#[test]
fn a_train_covers_the_ground_evenly_where_a_curve_is_measured_wrong() {
    // A bend, then the second track's way out of it, as a real route has them.
    let ribbon = Guid([1, 0]);
    let graph = TrackGraph::new(&Network {
        ribbons: vec![Ribbon {
            id: ribbon,
            length: 343.0,
            heights: vec![],
            properties: vec![],
            curves: vec![],
            superelevated: false,
            one_way: None,
            edits: 0,
        }],
        ..Network::default()
    });
    let bend = world::Curve {
        start: Position {
            tile: [0; 2],
            offset: [0.0; 2],
        },
        direction: [0.0, 1.0],
        length: 100.0,
        shape: CurveShape::Arc {
            curvature: 0.001,
            sign: 1.0,
        },
    };
    let end = bend.at(100.0);
    let out = world::Curve {
        start: Position {
            tile: [0; 2],
            offset: end.position.map(|part| part as f32),
        },
        direction: end.direction,
        length: 243.0,
        shape: CurveShape::Easement {
            sharpness: 4.65109e-6,
            offset: 8.0,
            l0: 243.0,
            curve_sign: 1.0,
            traversal_sign: -1.0,
            l0_offset: [0.0; 4],
            l0_tangent: [0.0; 2],
        },
    };
    let shapes = Shapes::from([(ribbon, (vec![bend, out], Vec::new()))]);
    let rails = Rails {
        graph: &graph,
        shapes: &shapes,
    };
    for forward in [true, false] {
        let at = if forward { 60.0 } else { 330.0 };
        let mut place = TrackFollower {
            ribbon,
            at,
            forward,
        };
        let point = |place: &TrackFollower| {
            let (curves, heights) = &shapes[&ribbon];
            world::point_at(curves, heights, place.at).unwrap().position
        };
        for _ in 0..500 {
            let before = point(&place);
            assert_eq!(rails.go(&mut place, 0.5, |_| true), 0.0);
            let after = point(&place);
            let gone = (after[0] - before[0]).hypot(after[2] - before[2]);
            assert!((gone - 0.5).abs() < 5e-4, "{gone} at {}", place.at);
        }
        // And back again to where it was.
        rails.go(&mut place, -250.0, |_| true);
        assert!((place.at - at).abs() < 0.02, "{}", place.at);
    }
}

#[test]
fn a_child_stands_on_the_node_its_blueprint_names() {
    let shift = |x| Mat4::from_translation(Vec3::new(x, 0.0, 0.0));
    let node = |name: &str, parent, x| assets::Transform {
        name: name.to_owned(),
        parent,
        local: shift(x).to_cols_array(),
    };
    let nodes = render::Nodes::new(&assets::Model {
        materials: vec![],
        transforms: vec![node("body", None, 1.0), node("Seat", Some(0), 7.0)],
        vertex_buffers: vec![],
        indices: vec![],
        draws: vec![],
        min: [0.0; 3],
        max: [0.0; 3],
    });
    let at = |name, pose| {
        to_vehicle(shift(0.5), name, false, Some((&nodes, pose)))
            .w_axis
            .x
    };
    assert_eq!(at(Some("seat"), None), 8.5);
    assert_eq!(at(Some("missing"), None), 0.5);
    assert_eq!(at(None, None), 0.5);
    // Only on an animated model is the start of the name enough.
    let start = |animated| to_vehicle(shift(0.5), Some("SEA"), animated, Some((&nodes, None)));
    assert_eq!([true, false].map(|of| start(of).w_axis.x), [8.5, 0.5]);
    assert_eq!(
        to_vehicle(shift(0.5), Some("seat"), false, None),
        shift(0.5)
    );

    // It goes along when the node moves.
    let mut pose = nodes.rest_pose();
    nodes.pose_node(
        &mut pose,
        "seat",
        Some(Vec3::new(2.0, 0.0, 0.0)),
        None,
        None,
    );
    nodes.solve(&mut pose);
    assert_eq!(at(Some("seat"), Some(&pose)), 3.5);
}

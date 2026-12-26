//! Prints the nodes and ribbons of each slip or 3-way: `slips ROUTE_FOLDER [double|single|three] [COUNT]`.
use std::collections::HashMap;

use world::{End, Route, point_at};

fn main() {
    let mut args = std::env::args_os().skip(1);
    let folder = args
        .next()
        .expect("usage: slips ROUTE [double|single|three] [COUNT]");
    let kind = match args.next().and_then(|a| a.into_string().ok()).as_deref() {
        Some("single") => "cSingleSlipPattern",
        Some("three") => "c3WayPattern",
        _ => "cDoubleSlipPattern",
    };
    let count: usize = args
        .next()
        .and_then(|a| a.into_string().ok()?.parse().ok())
        .unwrap_or(1);
    let route = Route::open(folder).expect("route");
    let track = route.track().expect("track");
    let mut curves = HashMap::new();
    for tile in route.tiles(world::Layer::Scenery).unwrap_or_default() {
        for (id, c) in route.track_curves(tile).unwrap_or_default() {
            curves.insert(id, c);
        }
    }
    let ribbons: HashMap<_, _> = track.ribbons.iter().map(|r| (r.id, r)).collect();
    let mut by_junction: Vec<(usize, Vec<&world::Node>)> = Vec::new();
    for node in &track.nodes {
        if let Some((index, _)) = node.junction
            && track.junctions[index].kind == kind
        {
            match by_junction.iter_mut().find(|(i, _)| *i == index) {
                Some((_, v)) => v.push(node),
                None => by_junction.push((index, vec![node])),
            }
        }
    }
    println!("{} {kind}", by_junction.len());
    if std::env::var_os("LAY").is_some() {
        lay_all(
            &curves,
            &ribbons,
            &by_junction,
            kind == "cSingleSlipPattern",
        );
        return;
    }
    for (index, nodes) in by_junction.into_iter().take(count) {
        println!("junction {index}, state {}", track.junctions[index].state);
        for node in nodes {
            println!("  node {:?}", node.junction);
            for c in &node.connections {
                let (Some(r), Some(cv)) = (ribbons.get(&c.ribbon), curves.get(&c.ribbon)) else {
                    println!("    {:?} (no curve)", c);
                    continue;
                };
                let (a, b) = if c.end == End::Start {
                    (0.0, 0.1)
                } else {
                    (r.length, r.length - 0.1)
                };
                let (Some(p), Some(q)) = (point_at(cv, &r.heights, a), point_at(cv, &r.heights, b))
                else {
                    continue;
                };
                let h = (q.position[0] - p.position[0])
                    .atan2(q.position[2] - p.position[2])
                    .to_degrees();
                println!(
                    "    ribbon {:?} {:?} len {:.2} at {:.2},{:.2},{:.2} heading {:.1}",
                    c.ribbon, c.end, r.length, p.position[0], p.position[1], p.position[2], h
                );
            }
        }
    }
}

/// Lays every double slip with the usual rail sizes and prints what each ribbon gets.
fn lay_all(
    curves: &HashMap<world::Guid, Vec<world::Curve>>,
    ribbons: &HashMap<world::Guid, &world::Ribbon>,
    slips: &[(usize, Vec<&world::Node>)],
    single: bool,
) {
    for (index, nodes) in slips {
        let mut at: [Option<&world::Node>; 5] = Default::default();
        for node in nodes {
            if let Some((_, k)) = node.junction {
                at[k as usize] = Some(node);
            }
        }
        let pick = |n: usize, c: usize| at[n]?.connections.get(c);
        let order: &[(usize, usize)] = if single {
            &[(0, 0), (0, 1), (2, 2), (2, 3), (1, 1), (1, 0), (0, 2)]
        } else {
            &[
                (0, 0),
                (0, 1),
                (1, 0),
                (1, 1),
                (2, 0),
                (2, 1),
                (3, 0),
                (3, 1),
                (0, 2),
                (3, 2),
            ]
        };
        let mut lines = Vec::new();
        let mut arms = vec![(0usize, false); order.len()];
        for (i, &(n, c)) in order.iter().enumerate() {
            let Some(conn) = pick(n, c) else { return };
            let (Some(r), Some(cv)) = (ribbons.get(&conn.ribbon), curves.get(&conn.ribbon)) else {
                return;
            };
            lines.push(world::TrackLine {
                curves: cv,
                heights: &r.heights,
                half: 0.7525,
                rail_width: 0.07,
                timbers: world::TimberRules {
                    pitch: 0.65,
                    max_length: 4.5,
                    overhang: 0.45,
                },
                guard: world::GuardRules::default(),
            });
            arms[i] = (i, conn.end == End::Start);
        }
        // The ways out of the points at node 0, which the blades move with.
        let switches = [world::Switch {
            exits: vec![arms[1], arms[order.len() - if single { 1 } else { 2 }]],
            turnout: false,
        }];
        let result = if single {
            world::overlaps(
                &lines,
                &switches,
                &[],
                &[],
                &[],
                &[world::SingleSlip {
                    ribbons: arms.clone().try_into().expect("seven"),
                }],
            )
        } else {
            world::overlaps(
                &lines,
                &switches,
                &[],
                &[],
                &[world::DoubleSlip {
                    ribbons: arms.clone().try_into().expect("ten"),
                }],
                &[],
            )
        };
        println!("slip {index}");
        for (i, o) in result.iter().enumerate() {
            println!("  ribbon {i}: cuts {:?} legs {}", o.cuts, o.legs.len());
            for b in &o.blades {
                println!("    {b:?}");
            }
        }
    }
}

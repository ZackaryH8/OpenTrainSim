//! Lists the junctions of a route with where they are: `junctions ROUTE_FOLDER`.
use std::collections::HashMap;

use world::{End, Route, point_at};

fn main() {
    let folder = std::env::args_os().nth(1).expect("usage: junctions ROUTE");
    let route = Route::open(folder).expect("route");
    let track = route.track().expect("track");
    let mut curves = HashMap::new();
    for tile in route.tiles(world::Layer::Scenery).unwrap_or_default() {
        for (id, c) in route.track_curves(tile).unwrap_or_default() {
            curves.insert(id, c);
        }
    }
    let ribbons: HashMap<_, _> = track.ribbons.iter().map(|r| (r.id, r)).collect();
    for node in &track.nodes {
        if let Some((index, _)) = node.junction
            && track.junctions[index].kind == "cCrossingPattern"
            && node.connections.len() == 4
        {
            // Heading of each arm going out from the middle, in degrees.
            let mut out = Vec::new();
            for c in &node.connections {
                let (Some(r), Some(cv)) = (ribbons.get(&c.ribbon), curves.get(&c.ribbon)) else {
                    break;
                };
                let at = if c.end == End::Start {
                    0.1
                } else {
                    r.length - 0.1
                };
                let at0 = if c.end == End::Start { 0.0 } else { r.length };
                let (Some(a), Some(b)) =
                    (point_at(cv, &r.heights, at0), point_at(cv, &r.heights, at))
                else {
                    break;
                };
                let d = [b.position[0] - a.position[0], b.position[2] - a.position[2]];
                out.push(d[0].atan2(d[1]).to_degrees());
            }
            if out.len() == 4 {
                // The way through: the main line from arm 0 to arm 2, the other from arm 3 to arm 1.
                let a = (out[2] + out[0] + 180.0) % 360.0; // not used
                let _ = a;
                let norm = |x: f64| ((x + 540.0) % 360.0) - 180.0;
                let main = norm(out[2]);
                let cross = norm(out[1]); // arm 3 to arm 1 goes out along arm 1
                let c0 = &node.connections[0];
                let (r0, v0) = (ribbons[&c0.ribbon], &curves[&c0.ribbon]);
                let at0 = if c0.end == End::Start { 0.0 } else { r0.length };
                let p = point_at(v0, &r0.heights, at0)
                    .map(|p| p.position)
                    .unwrap_or_default();
                println!(
                    "CROSSING at {:.1},{:.1},{:.1} main {:.0} cross(3->1) {:.0} angle {:.0}",
                    p[0],
                    p[1],
                    p[2],
                    main,
                    cross,
                    norm(cross - main)
                );
            }
            continue;
        }
        let Some((index, slot)) = node.junction else {
            continue;
        };
        let junction = &track.junctions[index];
        let Some(connection) = node.connections.first() else {
            continue;
        };
        let (Some(ribbon), Some(c)) = (
            ribbons.get(&connection.ribbon),
            curves.get(&connection.ribbon),
        ) else {
            continue;
        };
        let at = if connection.end == End::Start {
            0.0
        } else {
            ribbon.length
        };
        if let Some(p) = point_at(c, &ribbon.heights, at) {
            println!(
                "{} slot {slot} conns {} at {:.1},{:.1},{:.1}",
                junction.kind,
                node.connections.len(),
                p.position[0],
                p.position[1],
                p.position[2]
            );
        }
    }
}

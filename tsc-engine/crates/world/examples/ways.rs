//! Finds the way of the player's train in every installed scenario and says how much of it there
//! is: `cargo run --release -p world --example ways`.

use std::collections::HashMap;
use std::time::Instant;

use world::{
    Direction, LineUse, PropertyKind, Router, Stop, TrackFollower, TrackGraph, Traffic,
    points_along,
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let game = world::install_dir();
    for route in std::fs::read_dir(game.join("Content/Routes"))?.flatten() {
        let Ok(route) = world::Route::open(route.path()) else {
            continue;
        };
        let Ok(network) = route.track() else {
            continue;
        };
        let graph = TrackGraph::new(&network);
        let mut lines = HashMap::new();
        let mut markers: HashMap<String, Vec<_>> = HashMap::new();
        for ribbon in &network.ribbons {
            let line = LineUse::new(ribbon.length, &ribbon.properties, None);
            lines.insert(ribbon.id, line);
            for property in &ribbon.properties {
                if let PropertyKind::Item { label, .. } = &property.kind
                    && let Some(label) = label
                {
                    markers.entry(label.clone()).or_default().push(ribbon.id);
                }
            }
        }
        println!("{} ribbons {}", route.folder().display(), lines.len());
        for folder in route.scenarios()? {
            let Ok(scenario) = world::Scenario::open(&folder) else {
                continue;
            };
            let Some(player) = scenario.player() else {
                continue;
            };
            let (Some(driver), Some(front)) = (&player.driver, &player.front) else {
                continue;
            };
            let mut markers = markers.clone();
            for (ribbon, property) in &scenario.network.added {
                if let PropertyKind::Item { label, .. } = &property.kind
                    && let Some(label) = label
                {
                    markers.entry(label.clone()).or_default().push(*ribbon);
                }
            }
            let targets = driver.instructions.iter().filter(|i| i.active);
            let targets = targets.flat_map(|i| &i.targets).chain(&driver.destination);
            let targets: Vec<_> = targets.map(|t| (&t.entity, t.reversing)).collect();
            let stops: Vec<_> = targets
                .iter()
                .filter_map(|&(name, reversing)| {
                    Some(Stop {
                        ribbons: markers.get(name.as_str())?.clone(),
                        reversing,
                    })
                })
                .collect();
            if stops.is_empty() {
                continue;
            }
            let start = TrackFollower {
                ribbon: front.ribbon,
                at: front.at,
                forward: front.direction != Direction::Backwards,
            };
            let back = player.rear.as_ref().unwrap_or(front);
            let back = TrackFollower {
                ribbon: back.ribbon,
                at: back.at,
                forward: back.direction == Direction::Backwards,
            };
            let router = Router {
                graph: &graph,
                lines: &lines,
                traffic: Traffic::of(driver.service_class),
                electric: false,
                length: 20.0 * player.vehicles.len() as f32,
            };
            let began = Instant::now();
            let way = router.way(&[start, back], &stops);
            let took = began.elapsed();
            // How many of the stops lie on it, in order.
            let mut legs = way.iter();
            let mut leg = legs.next();
            let reached = stops
                .iter()
                .take_while(|stop| {
                    while let Some(at) = leg {
                        if stop.ribbons.contains(&at.ribbon) {
                            return true;
                        }
                        leg = legs.next();
                    }
                    false
                })
                .count();
            let metres: f32 = way.iter().filter_map(|leg| graph.length(leg.ribbon)).sum();
            let points = points_along(&graph, &way);
            let wrong = points.iter().filter(|(junction, states)| {
                let state = graph.state(*junction);
                state.is_some_and(|state| !states.contains(&state))
            });
            let wrong: Vec<_> = wrong.map(|(at, _)| network.junctions[*at].manual).collect();
            println!(
                "  {} {}: {reached} of {} stops ({} known), {:.1} km, points {} ({} to set, {} by hand), {took:.0?}",
                if reached == targets.len() {
                    "ok "
                } else {
                    "???"
                },
                folder.file_name().unwrap_or_default().display(),
                targets.len(),
                stops.len(),
                metres / 1000.0,
                points.len(),
                wrong.len(),
                wrong.iter().filter(|by_hand| **by_hand).count(),
            );
        }
    }
    Ok(())
}

//! Lists the coupling jobs of every scenario of a route: `couplings ROUTE_FOLDER...`.
use world::{InstructionKind, Scenario};

fn main() {
    for route in std::env::args().skip(1) {
        let Ok(folders) = std::fs::read_dir(format!("{route}/Scenarios")) else {
            continue;
        };
        for folder in folders.flatten() {
            let Ok(scenario) = Scenario::open(folder.path()) else {
                continue;
            };
            let on_track = |c: &&world::Consist| {
                !c.vehicles.is_empty() && c.front.is_some_and(|f| !f.ribbon.is_null())
            };
            println!(
                "{} {:?}: {} consists, {} on the track, {} in portals",
                folder.path().display(),
                scenario.properties.name.any(),
                scenario.consists.len(),
                scenario.consists.iter().filter(on_track).count(),
                scenario
                    .consists
                    .iter()
                    .filter(|c| !c.portal.is_empty())
                    .count(),
            );
            for driver in scenario.consists.iter().filter_map(|c| c.driver.as_ref()) {
                for instruction in &driver.instructions {
                    if instruction.kind != InstructionKind::ConsistOperations {
                        continue;
                    }
                    for t in &instruction.targets {
                        println!(
                            "   player={} {} at {:?}: {:?}",
                            driver.player, t.operation, t.entity, t.vehicles
                        );
                    }
                }
            }
        }
    }
}

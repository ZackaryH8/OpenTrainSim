//! Lists the spawn points of every scenario of a route: `spawns ROUTE_FOLDER`.
use world::Scenario;

fn main() {
    let route = std::env::args().nth(1).expect("route folder");
    let mut folders: Vec<_> = std::fs::read_dir(format!("{route}/Scenarios"))
        .expect("Scenarios folder")
        .flatten()
        .map(|entry| entry.path())
        .collect();
    folders.sort();
    for folder in folders {
        let Ok(scenario) = Scenario::open(&folder) else {
            continue;
        };
        for spawn in &scenario.network.spawn_points {
            println!(
                "{}  {:?} at {:.1} {:?} {:?} len {} to {} places",
                folder.file_name().unwrap().to_string_lossy(),
                spawn.name,
                spawn.at,
                spawn.direction,
                spawn.offset,
                spawn.max_length,
                spawn.destinations.len()
            );
        }
    }
}

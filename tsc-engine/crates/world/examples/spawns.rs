//! Lists the spawn points of every scenario of a route: `spawns ROUTE_FOLDER`; with `POS=1` also
//! where each stands.
use world::Scenario;

fn main() {
    let route = std::env::args().nth(1).expect("route folder");
    let mut folders: Vec<_> = std::fs::read_dir(format!("{route}/Scenarios"))
        .expect("Scenarios folder")
        .flatten()
        .map(|entry| entry.path())
        .collect();
    folders.sort();
    let route_open = world::Route::open(&route).expect("route");
    let mut curves = std::collections::HashMap::new();
    if std::env::var_os("POS").is_some() {
        for tile in route_open.tiles(world::Layer::Scenery).unwrap_or_default() {
            for (id, c) in route_open.track_curves(tile).unwrap_or_default() {
                curves.insert(id, c);
            }
        }
    }
    let track = route_open.track().ok();
    for folder in folders {
        let Ok(scenario) = Scenario::open(&folder) else {
            continue;
        };
        for spawn in &scenario.network.spawn_points {
            if let (Some(t), Some(c)) = (&track, curves.get(&spawn.ribbon))
                && let Some(r) = t.ribbons.iter().find(|r| r.id == spawn.ribbon)
                && let Some(p) = world::point_at(c, &r.heights, spawn.at)
            {
                println!("pos {:?}", p.position);
            }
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

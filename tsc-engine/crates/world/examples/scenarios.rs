//! Prints what the installed scenarios say about scoring, conditions and named objects:
//! `cargo run -p world --example scenarios`.

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let game = world::install_dir();
    let routes = std::fs::read_dir(game.join("Content/Routes"))?;
    for route in routes.flatten() {
        let Ok(route) = world::Route::open(route.path()) else {
            continue;
        };
        for folder in route.scenarios()? {
            let scenario = match world::Scenario::open(&folder) {
                Ok(scenario) => scenario,
                Err(error) => {
                    println!("{error}");
                    continue;
                }
            };
            let properties = &scenario.properties;
            let places = scenario.places()?;
            let driver = scenario.player().and_then(|player| player.driver.as_ref());
            let instructions = driver.map_or(&[][..], |driver| &driver.instructions);
            let conditions: Vec<_> = instructions
                .iter()
                .filter(|instruction| !instruction.condition.is_empty())
                .map(|instruction| (&instruction.condition, instruction.kind))
                .collect();
            let levels: Vec<_> = instructions.iter().map(|i| i.activation_level).collect();
            let stops = instructions.iter().filter(|i| i.stops_train).count();
            if properties.career_rules.is_none() && places.is_empty() && conditions.is_empty() {
                continue;
            }
            println!("{} {}", properties.class, folder.display());
            if let Some(rules) = &properties.career_rules {
                println!("  {rules:?}");
            }
            println!("  conditions {conditions:?} levels {levels:?} stopping {stops}");
            for (name, place) in places {
                let at = place.placement.map(|at| at.position);
                println!("  {name:?} at {at:?}, {} shots", place.shots.len());
            }
        }
    }
    Ok(())
}

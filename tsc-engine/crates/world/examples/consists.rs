//! Lists the consists of a scenario: `consists SCENARIO_FOLDER`.
use world::Scenario;

fn main() {
    let folder = std::env::args().nth(1).expect("scenario folder");
    let scenario = Scenario::open(folder).expect("scenario");
    println!("{}", scenario.properties.name.any());
    for consist in &scenario.consists {
        let player = consist.driver.as_ref().is_some_and(|d| d.player);
        println!(
            "consist player={player} vehicles={} front={:?}",
            consist.vehicles.len(),
            consist.front
        );
        for v in &consist.vehicles {
            println!("   {:?} {} {:?}", v.kind, v.number, v.entity.blueprint);
        }
    }
}

//! Prints what a light blueprint holds. Run: `cargo run -p world --example light -- FILE`
fn main() {
    let path = std::env::args().nth(1).expect("a blueprint file");
    let bytes = std::fs::read(path).expect("readable");
    let blueprint = world::ObjectBlueprint::read(&bytes).expect("a blueprint");
    println!("{:#?}", blueprint.light);
}

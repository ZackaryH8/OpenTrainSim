//! Research tool: prints every translation key of one node of a clip.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let an = assets::read_animation(&std::fs::read(&a[1]).unwrap()).unwrap();
    println!("duration {}", an.duration);
    for t in an.tracks.iter().filter(|t| t.node == a[2]) {
        for (i, k) in t.translations.iter().enumerate() {
            println!("{i:3} {k:?}");
        }
    }
}

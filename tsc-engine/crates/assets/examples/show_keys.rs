//! Research tool: prints every rotation key of one node of a clip.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let an = assets::read_animation(&std::fs::read(&a[1]).unwrap()).unwrap();
    for t in an.tracks.iter().filter(|t| t.node == a[2]) {
        for (i, k) in t
            .rotations
            .iter()
            .enumerate()
            .step_by(a.get(3).map_or(5, |s| s.parse().unwrap()))
        {
            let q = k.quaternion;
            println!(
                "{i:3} {:+.3} {:+.3} {:+.3} {:+.3} neg={}",
                q[0], q[1], q[2], q[3], k.negate
            );
        }
    }
}

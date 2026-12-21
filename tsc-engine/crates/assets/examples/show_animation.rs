//! Research tool: prints each track's first and last keys, rotations also as axis and degrees.
fn axis(q: [f32; 4]) -> String {
    let w = q[3].clamp(-1.0, 1.0);
    let a = 2.0 * w.acos();
    let s = (1.0 - w * w).sqrt().max(1e-6);
    format!(
        "{:.1}deg about [{:.2} {:.2} {:.2}]",
        a.to_degrees(),
        q[0] / s,
        q[1] / s,
        q[2] / s
    )
}

fn main() {
    let a =
        assets::read_animation(&std::fs::read(std::env::args().nth(1).unwrap()).unwrap()).unwrap();
    println!("{} {}s", a.name, a.duration);
    for t in &a.tracks {
        println!(
            "{} T{} R{} mirrored {}",
            t.node,
            t.translations.len(),
            t.rotations.len(),
            t.mirrored
        );
        println!(
            "   t {:?} -> {:?}",
            t.translations.first(),
            t.translations.last()
        );
        if let (Some(f), Some(l)) = (t.rotations.first(), t.rotations.last()) {
            println!("   r {} -> {}", axis(f.quaternion), axis(l.quaternion));
        }
    }
}

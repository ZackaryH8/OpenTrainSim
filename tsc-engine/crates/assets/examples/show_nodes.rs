//! Research tool: prints transforms of a model with their determinant (negative = mirrored).
//! `cargo run -p assets --example show_nodes -- MODEL.GeoPcDx [WORD...]`
fn det3(m: &[f32; 16]) -> f32 {
    m[0] * (m[5] * m[10] - m[6] * m[9]) - m[1] * (m[4] * m[10] - m[6] * m[8])
        + m[2] * (m[4] * m[9] - m[5] * m[8])
}
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let m = assets::read_model(&std::fs::read(&a[1]).unwrap()).unwrap();
    for (i, t) in m.transforms.iter().enumerate() {
        let d = det3(&t.local);
        if a.len() == 2 && d < 0.0 || a[2..].iter().any(|w| t.name.contains(w.as_str())) {
            println!(
                "{i} {} parent {:?} det {d:.3} t={:?}",
                t.name,
                t.parent,
                &t.local[12..15]
            );
        }
    }
}

//! Research tool: prints the materials of a model and which draws use them.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let m = assets::read_model(&std::fs::read(&a[1]).unwrap()).unwrap();
    for (i, mat) in m.materials.iter().enumerate() {
        let uses: Vec<_> = m
            .draws
            .iter()
            .filter(|d| d.material == i)
            .map(|d| {
                d.transform
                    .map(|t| m.transforms[t].name.as_str())
                    .unwrap_or("-")
            })
            .collect();
        println!(
            "{i} {} shader={} blend={:?} test={:?} two={} depthw={} vis={} tex={:?} custom={:?} draws={:?}",
            mat.name,
            mat.shader,
            mat.blend,
            mat.alpha_test,
            mat.two_sided,
            mat.depth_write,
            mat.visible,
            mat.textures,
            mat.custom,
            uses
        );
    }
}

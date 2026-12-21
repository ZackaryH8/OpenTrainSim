//! Research tool: prints draws whose node name contains a word, with LOD ranges and bounds.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let m = assets::read_model(&std::fs::read(&a[1]).unwrap()).unwrap();
    for d in &m.draws {
        let name = d
            .transform
            .map(|t| m.transforms[t].name.as_str())
            .unwrap_or("-");
        if a[2..].iter().any(|w| name.contains(w.as_str())) {
            let vb = &m.vertex_buffers[d.vertex_buffer];
            let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
            for i in d.first_index..d.first_index + d.index_count {
                let v = vb.vertices[(m.indices[i as usize] as i64 + d.base_vertex as i64) as usize]
                    .position;
                for k in 0..3 {
                    lo[k] = lo[k].min(v[k]);
                    hi[k] = hi[k].max(v[k]);
                }
            }
            println!(
                "{name} mat={} idx={} lod={:?} sort={:?} bbox {:?}..{:?}",
                d.material, d.index_count, d.lod, d.sort, lo, hi
            );
        }
    }
}

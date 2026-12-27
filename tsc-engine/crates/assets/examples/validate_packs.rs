//! Research tool: reads every `.GeoPcDx` under an Assets folder with its pack's key, and checks
//! the result in a way the reader's own checks do not: triangles must be small next to the model.
//!
//! `cargo run --release -p assets --example validate_packs -- <Assets folder>`

use std::path::{Path, PathBuf};

use assets::{Library, read_model, read_model_with_key};

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() {
            walk(&p, out);
        } else if p
            .extension()
            .is_some_and(|x| x.eq_ignore_ascii_case("geopcdx"))
        {
            out.push(p);
        }
    }
}

/// True if the triangles are small next to the vertex cloud they are drawn from, which shuffled
/// or wrongly decoded data is not: the median edge is under a fifth of the diagonal.
fn coherent(model: &assets::Model) -> bool {
    let mut edges = Vec::new();
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    for draw in &model.draws {
        let vertices = &model.vertex_buffers[draw.vertex_buffer].vertices;
        let at = |i: u32| {
            vertices
                .get((draw.base_vertex + i) as usize)
                .map(|v| v.position)
        };
        let range = draw.first_index as usize..(draw.first_index + draw.index_count) as usize;
        for t in model.indices[range].as_chunks::<3>().0 {
            let (Some(a), Some(b), Some(c)) = (at(t[0]), at(t[1]), at(t[2])) else {
                return false;
            };
            for p in [a, b, c] {
                for k in 0..3 {
                    lo[k] = lo[k].min(p[k]);
                    hi[k] = hi[k].max(p[k]);
                }
            }
            let d = |p: [f32; 3], q: [f32; 3]| {
                (0..3).map(|k| (p[k] - q[k]).powi(2)).sum::<f32>().sqrt()
            };
            edges.extend([d(a, b), d(b, c), d(c, a)]);
        }
    }
    if edges.is_empty() {
        return true;
    }
    edges.sort_by(f32::total_cmp);
    let diagonal = (0..3).map(|k| (hi[k] - lo[k]).powi(2)).sum::<f32>().sqrt();
    edges[edges.len() / 2] < 0.2 * diagonal
}

fn main() {
    let root = PathBuf::from(std::env::args().nth(1).expect("Assets folder"));
    let library = Library::new(&root);
    let mut files = Vec::new();
    walk(&root, &mut files);
    files.sort();

    // (plain ok, needed key and ok, inside box) per outcome
    let (mut plain, mut keyed, mut failed, mut incoherent_plain, mut incoherent_keyed) =
        (0, 0, 0, 0, 0);
    for path in files {
        let rel = path.strip_prefix(&root).unwrap();
        let mut parts = rel
            .components()
            .map(|c| c.as_os_str().to_string_lossy().into_owned());
        let (provider, product) = (
            parts.next().unwrap_or_default(),
            parts.next().unwrap_or_default(),
        );
        let key = library.pack_key(&provider, &product);
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        let was_plain = read_model(&bytes).is_ok();
        match read_model_with_key(&bytes, key.as_deref()) {
            Ok(model) => {
                if was_plain {
                    plain += 1;
                } else {
                    keyed += 1;
                }
                if !coherent(&model) {
                    if was_plain {
                        incoherent_plain += 1;
                    } else {
                        incoherent_keyed += 1;
                    }
                }
            }
            Err(error) => {
                failed += 1;
                println!("FAIL {}: {error}", rel.display());
            }
        }
    }
    println!(
        "read plain: {plain} ({incoherent_plain} incoherent); with a key: {keyed} ({incoherent_keyed} incoherent); failed: {failed}"
    );
}

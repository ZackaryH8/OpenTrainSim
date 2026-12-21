//! Research tool: dumps index/vertex buffers and primitive sets of every `.GeoPcDx` under a folder.
//!
//! `cargo run --release -p assets --example dump_indices -- <Assets folder> <out folder>`
//! Writes `<out>/<n>.idx` (raw index blob), `<n>.vb<k>` (raw vertex blobs) and one line per
//! file in `<out>/manifest.jsonl`.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use serz::Element;
use serz::lookup::*;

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

fn sets(node: &Element, out: &mut Vec<String>) {
    if let Some(l) = list(node, "PrimitiveSetByDesc") {
        for s in elements(l) {
            let g = |n| value(s, n).and_then(integer).unwrap_or(-1);
            out.push(format!(
                "{{\"t\":\"{}\",\"n\":{},\"start\":{},\"base\":{},\"vmin\":{},\"vrange\":{}}}",
                text(s, "PrimitiveType").unwrap_or("?"),
                g("NumPrimitives"),
                g("IndexArrayStart"),
                g("VertexIndexBase"),
                g("MinVertexIndex"),
                g("NumVertexIndices"),
            ));
        }
    }
    if let Some(l) = list(node, "Child") {
        for c in elements(l) {
            sets(c, out);
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (root, out) = (Path::new(&args[1]), Path::new(&args[2]));
    std::fs::create_dir_all(out).unwrap();
    let mut files = Vec::new();
    walk(root, &mut files);
    files.sort();
    let mut manifest = String::new();
    for (n, path) in files.iter().enumerate() {
        let Ok(bytes) = std::fs::read(path) else {
            continue;
        };
        let Ok(Some(doc)) = serz::read(&bytes) else {
            continue;
        };
        let ids = Ids::new(&doc.root);
        let Some(data) = ids.object(&doc.root, "VertexData") else {
            continue;
        };
        let Some(ib) = ids.object(data, "IndexBuffer") else {
            continue;
        };
        let idx = blob(ib).unwrap_or(&[]);
        std::fs::write(out.join(format!("{n}.idx")), idx).unwrap();
        let mut vbs = String::new();
        if let Some(l) = list(data, "VertexBuffer") {
            for (k, vb) in ids.objects(l).enumerate() {
                let b = blob(vb).unwrap_or(&[]);
                std::fs::write(out.join(format!("{n}.vb{k}")), b).unwrap();
                let vt = ids.object(vb, "VertexType");
                let _ = write!(
                    vbs,
                    "{}{{\"k\":{k},\"nv\":{},\"bytes\":{},\"type\":\"{}\",\"fvf\":{}}}",
                    if k > 0 { "," } else { "" },
                    value(vb, "NumVertices").and_then(integer).unwrap_or(-1),
                    b.len(),
                    vt.map_or("", |v| &*v.name),
                    vt.and_then(|v| value(v, "FVF"))
                        .and_then(integer)
                        .unwrap_or(-1),
                );
            }
        }
        let mut ps = Vec::new();
        if let Some(l) = list(&doc.root, "Root") {
            for c in ids.objects(l) {
                sets(c, &mut ps);
            }
        }
        let _ = writeln!(
            manifest,
            "{{\"n\":{n},\"ib_id\":{},\"ib_owner\":{},\"vd_id\":{},\"path\":\"{}\",\"num_indices\":{},\"bpi\":{},\"idx_bytes\":{},\"vbs\":[{vbs}],\"sets\":[{}]}}",
            ib.id,
            match field(ib, "Owner") {
                Some(serz::Node::Reference { id, .. }) => i64::from(*id),
                _ => -1,
            },
            data.id,
            path.strip_prefix(root).unwrap().display(),
            value(ib, "NumIndices").and_then(integer).unwrap_or(-1),
            value(ib, "BytesPerIndex").and_then(integer).unwrap_or(-1),
            idx.len(),
            ps.join(","),
        );
    }
    std::fs::write(out.join("manifest.jsonl"), manifest).unwrap();
}

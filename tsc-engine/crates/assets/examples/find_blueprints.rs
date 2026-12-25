//! Lists the blueprints in every `Blueprints.pak` (and loose `.bin` files are not looked at)
//! whose bytes contain some text, such as a class name.
//! Run: `cargo run -rp assets --example find_blueprints -- GAME/Assets cHeadLightBlueprint [max [OUT_DIR]]`
//! With `OUT_DIR`, the files found are also saved there, named after their product.

use std::path::PathBuf;

fn main() {
    let mut args = std::env::args().skip(1);
    let root = PathBuf::from(args.next().expect("the Assets folder"));
    let needle = args.next().expect("the text to look for");
    let max: usize = args.next().and_then(|n| n.parse().ok()).unwrap_or(20);
    let out = args.next().map(PathBuf::from);
    let folders = |dir: &PathBuf| {
        let inner = dir.read_dir().into_iter().flatten().flatten();
        inner.map(|entry| entry.path()).filter(|path| path.is_dir())
    };
    for product in folders(&root).flat_map(|provider| folders(&provider)) {
        let Ok(bytes) = std::fs::read(product.join("Blueprints.pak")) else {
            continue;
        };
        let Ok(pak) = assets::Pak::parse(bytes) else {
            continue;
        };
        let relative = product.strip_prefix(&root).unwrap().to_string_lossy();
        let found: Vec<_> = pak
            .names()
            .filter(|name| {
                let data = pak.get(name).unwrap().data;
                data.windows(needle.len()).any(|w| w == needle.as_bytes())
            })
            .collect();
        if !found.is_empty() {
            println!("{relative}: {} blueprints", found.len());
            for name in found.iter().take(max) {
                println!("  {name}");
                if let Some(out) = &out {
                    let flat = format!(
                        "{}__{}",
                        relative.replace('/', "_"),
                        name.replace('\\', "_")
                    );
                    std::fs::create_dir_all(out).unwrap();
                    std::fs::write(out.join(flat), pak.get(name).unwrap().data).unwrap();
                }
            }
        }
    }
}

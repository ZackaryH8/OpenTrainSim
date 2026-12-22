//! Compares every `Blueprints.pak` under `Assets` with the files it caches.
//! Run: `cargo run -rp assets --example check_paks -- GAME/Assets`

use std::path::PathBuf;

fn main() {
    let root = PathBuf::from(std::env::args().nth(1).expect("the Assets folder"));
    let library = assets::Library::new(&root);
    let folders = |dir: &PathBuf| {
        let inner = dir.read_dir().into_iter().flatten().flatten();
        inner.map(|entry| entry.path()).filter(|path| path.is_dir())
    };
    for product in folders(&root).flat_map(|provider| folders(&provider)) {
        let Ok(bytes) = std::fs::read(product.join("Blueprints.pak")) else {
            continue;
        };
        let relative = product.strip_prefix(&root).unwrap().to_string_lossy();
        let pak = match assets::Pak::parse(bytes) {
            Ok(pak) => pak,
            Err(error) => {
                println!("{relative}: {error}");
                continue;
            }
        };
        let (mut current, mut stale, mut archived, mut differs, mut missing) = (0, 0, 0, 0, 0);
        for name in pak.names() {
            let entry = pak.get(name).unwrap();
            let path = format!("{relative}\\{name}");
            let written = library
                .find(&path)
                .and_then(|file| assets::file_time(std::fs::metadata(file).ok()?.modified().ok()?));
            match written {
                Some(time) if time == entry.time => current += 1,
                Some(_) => stale += 1,
                None => archived += 1,
            }
            match library.read(&path) {
                Some(Ok(file)) if file == entry.data => {}
                Some(_) => differs += 1,
                None => missing += 1,
            }
        }
        println!(
            "{relative}: {current} current, {stale} stale, {archived} not loose, \
             {differs} differ, {missing} missing"
        );
    }
}

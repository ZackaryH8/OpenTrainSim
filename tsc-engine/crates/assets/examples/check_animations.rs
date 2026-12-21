//! Reads every `.ban` below a folder and reports what fails.
//! `cargo run -p assets --example check_animations -- <folder>`

use std::{env, fs, path::Path};

fn walk(dir: &Path, found: &mut (usize, usize)) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk(&path, found);
        } else if path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("ban"))
        {
            found.0 += 1;
            match assets::read_animation(&fs::read(&path).unwrap()) {
                Ok(a)
                    if a.tracks.iter().all(|t| {
                        t.rotations
                            .iter()
                            .all(|q| q.quaternion.iter().all(|v| v.is_finite()))
                    }) => {}
                Ok(_) => {
                    found.1 += 1;
                    eprintln!("{}: not finite", path.display())
                }
                Err(e) => {
                    found.1 += 1;
                    eprintln!("{}: {e}", path.display())
                }
            }
        }
    }
}

fn main() {
    let mut found = (0, 0);
    walk(Path::new(&env::args().nth(1).expect("folder")), &mut found);
    println!("{} files, {} failed", found.0, found.1);
}

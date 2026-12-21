//! Opens every `.ap` under the given folders and reads every file in it.
//! Run: `cargo run -rp assets --example check_archives -- GAME/Assets GAME/Content`

use std::path::Path;

fn walk(dir: &Path, found: &mut Vec<std::path::PathBuf>) {
    for entry in dir.read_dir().into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk(&path, found);
        } else if path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("ap"))
        {
            found.push(path);
        }
    }
}

fn main() {
    let mut found = Vec::new();
    for arg in std::env::args().skip(1) {
        walk(Path::new(&arg), &mut found);
    }
    let (mut files, mut failed) = (0, 0);
    for path in &found {
        match assets::Archive::open(path) {
            Err(error) => {
                failed += 1;
                println!("{}: {error}", path.display());
            }
            Ok(archive) => {
                for name in archive.names() {
                    files += 1;
                    if !matches!(archive.read(name), Some(Ok(_))) {
                        failed += 1;
                        println!("{}: cannot read {name}", path.display());
                    }
                }
            }
        }
    }
    println!("{} archives, {files} files, {failed} failed", found.len());
}

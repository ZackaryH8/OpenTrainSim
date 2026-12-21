use std::path::{Path, PathBuf};

use crate::library::split_texture;

/// Finds the file for a texture name stored in a model, such as `..\textures\[00]166_main`.
///
/// Names are relative to the folder the model is in, and ignore case. The number in
/// brackets is not part of the file name.
pub fn resolve_texture(model_dir: &Path, name: &str) -> Option<PathBuf> {
    let (folder, file) = split_texture(name);
    let mut path = model_dir.to_path_buf();
    for part in folder.split(['\\', '/']).filter(|part| !part.is_empty()) {
        match part {
            "." => {}
            ".." => {
                if !path.pop() {
                    return None;
                }
            }
            _ => path = find_ignoring_case(&path, part)?,
        }
    }
    find_ignoring_case(&path, &format!("{file}.TgPcDx"))
}

/// The entry of `dir` called `name`, ignoring case. An exact match wins.
pub fn find_ignoring_case(dir: &Path, name: &str) -> Option<PathBuf> {
    let exact = dir.join(name);
    if exact.exists() {
        return Some(exact);
    }
    let wanted = name.to_lowercase();
    dir.read_dir()
        .ok()?
        .flatten()
        .find(|entry| entry.file_name().to_string_lossy().to_lowercase() == wanted)
        .map(|entry| entry.path())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_folders_and_ignores_case() {
        let root = std::env::temp_dir().join(format!("assets-path-{}", std::process::id()));
        let model_dir = root.join("Train/DMOS");
        std::fs::create_dir_all(&model_dir).unwrap();
        std::fs::create_dir_all(root.join("Train/Textures")).unwrap();
        let shared = root.join("Train/Textures/Main.TgPcDx");
        let beside = model_dir.join("plain.TgPcDx");
        std::fs::write(&shared, "").unwrap();
        std::fs::write(&beside, "").unwrap();

        let find = |name| resolve_texture(&model_dir, name);
        let found = [
            find(r"..\textures\[00]main"),
            find("[08]plain"),
            find("plain"),
        ];
        let missing = [find(r"..\textures\[00]other"), find(r"nowhere\[00]main")];
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(found, [Some(shared), Some(beside.clone()), Some(beside)]);
        assert_eq!(missing, [None, None]);
    }
}

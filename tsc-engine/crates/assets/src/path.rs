//! Finding files by a path whose letter case may not match the file system's.

use std::path::{Path, PathBuf};

use crate::library::split_texture;

/// Finds the file for a texture name stored in a model, such as `..\textures\[00]166_main`.
///
/// Names are relative to the folder the model is in, and ignore case. The number in
/// brackets is not part of the file name.
pub fn resolve_texture(model_dir: &Path, name: &str) -> Option<PathBuf> {
    let (folder, file) = split_texture(name);
    find_ignoring_case(model_dir, &format!("{folder}/{file}.TgPcDx"))
}

/// The file at `path` under `dir`, ignoring the case of `path`, with `\` or `/` between folders.
/// An exact match wins. Folders that differ only in case are one folder, as they are on Windows.
pub fn find_ignoring_case(dir: &Path, path: &str) -> Option<PathBuf> {
    let parts: Vec<_> = path
        .split(['\\', '/'])
        .filter(|part| !part.is_empty() && *part != ".")
        .collect();
    let mut base = dir.to_path_buf();
    let mut rest = parts.as_slice();
    while let Some(("..", after)) = rest.split_first().map(|(first, after)| (*first, after)) {
        if !base.pop() {
            return None;
        }
        rest = after;
    }
    let exact = rest.iter().fold(base.clone(), |path, part| path.join(part));
    if exact.exists() {
        return Some(exact);
    }
    let mut found = vec![base];
    for part in rest {
        if *part == ".." {
            found.retain_mut(PathBuf::pop);
            continue;
        }
        let wanted = part.to_lowercase();
        found = found
            .iter()
            .flat_map(|folder| {
                let mut matching: Vec<_> = folder
                    .read_dir()
                    .into_iter()
                    .flatten()
                    .flatten()
                    .filter(|entry| entry.file_name().to_string_lossy().to_lowercase() == wanted)
                    .map(|entry| entry.path())
                    .collect();
                matching.sort();
                matching
            })
            .collect();
    }
    found.into_iter().next()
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

        // A twin of `Textures` holding another file.
        std::fs::create_dir_all(root.join("Train/textures")).unwrap();
        let twin = root.join("Train/textures/other_twin.TgPcDx");
        std::fs::write(&twin, "").unwrap();

        let find = |name| resolve_texture(&model_dir, name);
        let in_twin = find(r"..\TEXTURES\other_twin");
        let found = [
            find(r"..\textures\[00]main"),
            find("[08]plain"),
            find("plain"),
        ];
        let missing = [find(r"..\textures\[00]other"), find(r"nowhere\[00]main")];
        // Where the file system ignores case, a found path keeps the case that was asked for,
        // so compare the files rather than the spelling.
        let real = |path: Option<PathBuf>| path.map(|p| p.canonicalize().unwrap());
        let found = found.map(real);
        let expected = [Some(shared), Some(beside.clone()), Some(beside)].map(real);
        let (in_twin, twin) = (real(in_twin), real(Some(twin)));
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(found, expected);
        assert_eq!(missing, [None, None]);
        assert_eq!(in_twin, twin);
    }
}

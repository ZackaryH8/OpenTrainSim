//! Files of a route or scenario, which may be loose or packed in an `.ap` archive in any folder
//! above them, as the game installs them. A loose file wins.
//! Spec: ../tsc-spec/specs/formats/ap.md

use std::collections::{BTreeMap, HashMap};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use crate::{Archive, find_ignoring_case};

/// How far above a file an archive holding it is looked for. A route's archives are in its own
/// folder, and `Scenarios/<id>/En/<file>` is the deepest file read from them.
const DEPTH: usize = 8;

/// The archives in each folder asked about. An archive added later is not seen.
static ARCHIVES: LazyLock<Mutex<HashMap<PathBuf, Arc<Vec<Archive>>>>> =
    LazyLock::new(Mutex::default);

/// The content of a file.
pub fn read_file(path: impl AsRef<Path>) -> io::Result<Vec<u8>> {
    let path = path.as_ref();
    match std::fs::read(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => packed(path)
            .find_map(|(archives, name)| archives.iter().find_map(|a| a.read(&name)))
            .unwrap_or(Err(error)),
        read => read,
    }
}

/// The file at `path` under `dir`, ignoring the case of `path`. Read it with [`read_file`].
pub fn find_file(dir: &Path, path: &str) -> Option<PathBuf> {
    find_ignoring_case(dir, path).or_else(|| {
        let file = dir.join(path.replace('\\', "/"));
        let held = packed(&file).any(|(archives, name)| archives.iter().any(|a| a.contains(&name)));
        held.then_some(file)
    })
}

/// The files and folders in a folder, loose and packed. Nothing if there is no such folder.
pub fn list_folder(folder: &Path) -> io::Result<Vec<PathBuf>> {
    // By lowercase name, so that a file both loose and packed is listed once.
    let mut found = BTreeMap::new();
    match std::fs::read_dir(folder) {
        Ok(entries) => {
            for entry in entries {
                let name = entry?.file_name();
                found.insert(name.to_string_lossy().to_lowercase(), folder.join(name));
            }
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    // The folder itself may hold archives, which have its files at their top.
    let own = (archives(folder), String::new());
    for (archives, inside) in std::iter::once(own).chain(packed(folder)) {
        for name in archives.iter().flat_map(|a| a.children(&inside)) {
            found
                .entry(name.to_lowercase())
                .or_insert_with(|| folder.join(name));
        }
    }
    Ok(found.into_values().collect())
}

/// The archives above a path, nearest first, each with the path's name inside them.
fn packed(path: &Path) -> impl Iterator<Item = (Arc<Vec<Archive>>, String)> + use<'_> {
    path.ancestors()
        .skip(1)
        .take(DEPTH)
        .filter_map(move |above| {
            let name = path.strip_prefix(above).ok()?.to_str()?.to_owned();
            Some((archives(above), name))
        })
}

/// The archives in a folder, in name order. Ones that are damaged are left out.
fn archives(folder: &Path) -> Arc<Vec<Archive>> {
    let lock = || ARCHIVES.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(found) = lock().get(folder) {
        return found.clone();
    }
    let mut paths: Vec<_> = folder
        .read_dir()
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("ap"))
        })
        .collect();
    paths.sort();
    let list: Vec<_> = paths
        .into_iter()
        .filter_map(|path| Archive::open(path).ok())
        .collect();
    let list = Arc::new(list);
    lock().insert(folder.to_owned(), list.clone());
    list
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::archive::tests::make_zip;

    #[test]
    fn reads_and_lists_packed_and_loose_files() {
        let root = std::env::temp_dir().join(format!("assets-files-{}", std::process::id()));
        std::fs::create_dir_all(root.join("Scenery")).unwrap();
        let zip = make_zip(&[
            ("RouteProperties.xml", b"packed"),
            ("Scenery/a.bin", b"packed"),
            ("Scenery/b.bin", b"packed"),
            ("Scenarios/One/En/Text.html", b"words"),
        ]);
        std::fs::write(root.join("MainContent.ap"), zip).unwrap();
        std::fs::write(root.join("Scenery/a.bin"), b"loose").unwrap();

        let read = |path: &str| read_file(root.join(path)).ok();
        let answers = [
            read("RouteProperties.xml"),
            read("Scenery/a.bin"),
            read("Scenery/b.bin"),
            read("Scenery/c.bin"),
        ];
        let names = |path: &str| {
            let found = list_folder(&root.join(path)).unwrap();
            found
                .iter()
                .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
        };
        let lists = [names("Scenery"), names("Scenarios"), names("Nothing")];
        let words = find_file(&root.join("Scenarios/One"), r"en\text.html").map(|p| read_file(&p));
        std::fs::remove_dir_all(&root).unwrap();

        let bytes = |text: &str| Some(text.as_bytes().to_vec());
        assert_eq!(
            answers,
            [bytes("packed"), bytes("loose"), bytes("packed"), None]
        );
        assert_eq!(lists, [vec!["a.bin", "b.bin"], vec!["One"], vec![]]);
        assert_eq!(words.unwrap().unwrap(), b"words");
    }
}

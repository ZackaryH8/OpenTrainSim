use std::collections::HashMap;
use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use crate::Archive;

/// The game's `Assets` folder. Finds files whatever the case of their names, and remembers what
/// is in each folder, so files added later may not be found.
pub struct Library {
    root: PathBuf,
    folders: Mutex<HashMap<PathBuf, Arc<Folder>>>,
    keys: Mutex<HashMap<String, Option<Arc<[u8]>>>>,
    archives: Mutex<HashMap<PathBuf, Arc<Vec<Archive>>>>,
}

/// Names in a folder by their lowercase form.
type Folder = HashMap<String, OsString>;

impl Library {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            folders: Mutex::default(),
            keys: Mutex::default(),
            archives: Mutex::default(),
        }
    }

    /// The `Assets` folder.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The file with a path relative to `Assets`, with `\` or `/` between folders.
    pub fn find(&self, path: &str) -> Option<PathBuf> {
        let mut found = self.root.clone();
        for part in parts(path)? {
            let name = self.folder(&found).get(&part.to_lowercase())?.clone();
            found.push(name);
        }
        Some(found)
    }

    /// The content of a file with a path relative to `Assets`, from the loose file if there is
    /// one, else from the `.ap` archives in the folders on its way. `None` if it is nowhere.
    // ASSUMPTION(Q09): loose files win; archives in one folder are tried in name order.
    pub fn read(&self, path: &str) -> Option<io::Result<Vec<u8>>> {
        let parts = parts(path)?;
        let mut found = self.root.clone();
        let mut visited = Vec::new();
        for (index, part) in parts.iter().enumerate() {
            visited.push((found.clone(), index));
            let Some(name) = self.folder(&found).get(&part.to_lowercase()).cloned() else {
                return visited.iter().rev().find_map(|(folder, index)| {
                    let rest = parts[*index..].join("/");
                    self.archives(folder)
                        .iter()
                        .find_map(|archive| archive.read(&rest))
                });
            };
            found.push(name);
        }
        Some(std::fs::read(found))
    }

    /// The archives in a folder, in name order. Ones that are damaged are left out.
    fn archives(&self, folder: &Path) -> Arc<Vec<Archive>> {
        let lock = || self.archives.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(found) = lock().get(folder) {
            return found.clone();
        }
        let mut names: Vec<_> = self
            .folder(folder)
            .iter()
            .filter(|(lower, _)| lower.ends_with(".ap"))
            .map(|(lower, name)| (lower.clone(), name.clone()))
            .collect();
        names.sort();
        let list: Vec<Archive> = names
            .into_iter()
            .filter_map(|(_, name)| Archive::open(folder.join(name)).ok())
            .collect();
        let list = Arc::new(list);
        lock().insert(folder.to_owned(), list.clone());
        list
    }

    /// The file of a blueprint. Its path is usually written with the ending `.xml`, whatever the
    /// file is.
    pub fn find_blueprint(&self, provider: &str, product: &str, path: &str) -> Option<PathBuf> {
        let stem = strip_ending(path, ".xml").or(strip_ending(path, ".bin"));
        let path = format!("{provider}/{product}/{}", stem.unwrap_or(path));
        self.find(&format!("{path}.bin"))
            .or_else(|| self.find(&format!("{path}.xml")))
    }

    /// The `EncryptionKey` of an add-on pack, from the `_.sbn` (or plain `_.bin`) in its folder.
    /// `None` for packs without one, whose models are not scrambled.
    pub fn pack_key(&self, provider: &str, product: &str) -> Option<Arc<[u8]>> {
        let id = format!("{provider}/{product}").to_lowercase();
        let lock = || self.keys.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(key) = lock().get(&id) {
            return key.clone();
        }
        let key = self.read_pack_key(&id).map(Arc::from);
        lock().insert(id, key.clone());
        key
    }

    fn read_pack_key(&self, folder: &str) -> Option<Vec<u8>> {
        let blueprint = match self.find(&format!("{folder}/_.sbn")) {
            Some(path) => crate::decrypt_sbn(&std::fs::read(path).ok()?, "_.sbn"),
            None => std::fs::read(self.find(&format!("{folder}/_.bin"))?).ok()?,
        };
        crate::read_pack_key(&blueprint).ok()
    }

    /// The key for a model named as in blueprints, which starts with its provider and product.
    pub fn model_key(&self, name: &str) -> Option<Arc<[u8]>> {
        let mut parts = parts(name)?.into_iter();
        self.pack_key(parts.next()?, parts.next()?)
    }

    /// An animation named as in blueprints, such as `DTG\Pack\Folder\doors`, loose or in an
    /// archive.
    pub fn read_animation(&self, name: &str) -> Option<Result<crate::Animation, crate::Error>> {
        let bytes = self.read(&format!("{name}.ban"))?;
        Some(
            bytes
                .map_err(|_| crate::Error::Inconsistent("animation file cannot be read"))
                .and_then(|bytes| crate::read_animation(&bytes)),
        )
    }

    /// The file of a model named as in blueprints, such as `RSC\Line\[00]hut`, and the folder to
    /// [find its textures](Self::find_texture) from.
    pub fn find_model<'a>(&self, name: &'a str) -> Option<(PathBuf, &'a str)> {
        self.find_beside_textures(name, "GeoPcDx")
    }

    /// As [`find_model`](Self::find_model), for a cross-section.
    pub fn find_cross_section<'a>(&self, name: &'a str) -> Option<(PathBuf, &'a str)> {
        self.find_beside_textures(name, "XSec")
    }

    fn find_beside_textures<'a>(&self, name: &'a str, ending: &str) -> Option<(PathBuf, &'a str)> {
        let (folder, file) = split_texture(name);
        Some((self.find(&format!("{folder}/{file}.{ending}"))?, folder))
    }

    /// The file for a texture name in a file that is in `folder`, as
    /// [`resolve_texture`](crate::resolve_texture) does for models outside the library.
    pub fn find_texture(&self, folder: &str, name: &str) -> Option<PathBuf> {
        let (up, file) = split_texture(name);
        self.find(&format!("{folder}/{up}/{file}.TgPcDx"))
    }

    fn folder(&self, path: &Path) -> Arc<Folder> {
        // A panic elsewhere cannot leave the map half changed.
        let lock = || self.folders.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(folder) = lock().get(path) {
            return folder.clone();
        }
        let names = path.read_dir().into_iter().flatten().flatten();
        let folder: Folder = names
            .map(|entry| entry.file_name())
            .map(|name| (name.to_string_lossy().to_lowercase(), name))
            .collect();
        let folder = Arc::new(folder);
        lock().insert(path.to_owned(), folder.clone());
        folder
    }
}

/// The folders and the file of a path, with `.` and `..` followed. `None` if it leaves the root.
fn parts(path: &str) -> Option<Vec<&str>> {
    let mut parts = Vec::new();
    for part in path.split(['\\', '/']) {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            _ => parts.push(part),
        }
    }
    Some(parts)
}

pub(crate) fn strip_ending<'a>(path: &'a str, ending: &str) -> Option<&'a str> {
    let (stem, found) = path.split_at_checked(path.len().checked_sub(ending.len())?)?;
    found.eq_ignore_ascii_case(ending).then_some(stem)
}

/// The folder and file of a texture name. The number in brackets is not part of the file name.
pub(crate) fn split_texture(name: &str) -> (&str, &str) {
    let (folder, file) = name.rsplit_once(['\\', '/']).unwrap_or(("", name));
    let stem = file
        .strip_prefix('[')
        .and_then(|rest| rest.split_once(']'))
        .map_or(file, |(_, stem)| stem);
    (folder, stem)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_files_in_any_case() {
        let root = std::env::temp_dir().join(format!("assets-library-{}", std::process::id()));
        let folder = root.join("RSC/Line/Scenery");
        std::fs::create_dir_all(&folder).unwrap();
        let (blueprint, texture) = (folder.join("Hut.bin"), folder.join("Brick.TgPcDx"));
        std::fs::write(&blueprint, "").unwrap();
        std::fs::write(&texture, "").unwrap();

        let library = Library::new(&root);
        let hut = library.find_blueprint("rsc", "LINE", r"scenery\hut.xml");
        let missing = library.find_blueprint("rsc", "line", r"scenery\house.xml");
        let brick = library.find_texture(r"RSC\Line\Scenery\deep", r"..\[00]brick");
        let outside = library.find(r"..\x");
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(hut, Some(blueprint));
        assert_eq!(missing, None);
        assert_eq!(brick, Some(texture));
        assert_eq!(outside, None);
    }

    #[test]
    fn reads_from_archives_beside_loose_files() {
        let root = std::env::temp_dir().join(format!("assets-library-ap-{}", std::process::id()));
        let folder = root.join("RSC/Line");
        std::fs::create_dir_all(&folder).unwrap();
        let zip = crate::archive::tests::make_zip(&[
            ("Scenery/Hut.bin", b"packed"),
            ("a.bin", b"packed"),
        ]);
        std::fs::write(folder.join("LineAssets.ap"), zip).unwrap();
        std::fs::write(folder.join("A.bin"), b"loose").unwrap();

        let library = Library::new(&root);
        let packed = library.read(r"rsc\line\scenery\HUT.bin");
        let loose = library.read("RSC/Line/a.bin");
        let missing = library.read("RSC/Line/b.bin");
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(packed.unwrap().unwrap(), b"packed");
        assert_eq!(loose.unwrap().unwrap(), b"loose");
        assert!(missing.is_none());
    }
}

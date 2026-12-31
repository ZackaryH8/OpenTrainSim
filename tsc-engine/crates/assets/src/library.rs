//! The game's `Assets` folder: finding files whatever the case of their names.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use crate::{Archive, Pak, Phrases};

mod packs;

pub use packs::Pack;

/// The game's `Assets` folder. Finds files whatever the case of their names, and remembers what
/// is in each folder, so files added later may not be found.
///
/// Folders whose names differ only in case, such as `textures` and `Textures`, are one folder, as
/// they are on Windows. If both hold a file, the one first in name order wins.
pub struct Library {
    root: PathBuf,
    folders: Mutex<HashMap<PathBuf, Arc<Folder>>>,
    keys: Mutex<HashMap<String, Option<Arc<[u8]>>>>,
    phrases: OnceLock<Option<Phrases>>,
    archives: Mutex<HashMap<PathBuf, Arc<Vec<Archive>>>>,
    paks: Mutex<HashMap<String, Option<Arc<Pak>>>>,
    /// The provider and product, in lowercase, of the packs in use.
    used: Mutex<BTreeSet<(String, String)>>,
}

/// Names in a folder by their lowercase form, each list in name order.
type Folder = HashMap<String, Vec<OsString>>;

impl Library {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            folders: Mutex::default(),
            keys: Mutex::default(),
            phrases: OnceLock::new(),
            archives: Mutex::default(),
            paks: Mutex::default(),
            used: Mutex::default(),
        }
    }

    /// The `Assets` folder.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The file with a path relative to `Assets`, with `\` or `/` between folders.
    pub fn find(&self, path: &str) -> Option<PathBuf> {
        let mut found = vec![self.root.clone()];
        for part in parts(path)? {
            found = self.matching(&found, part);
        }
        found.into_iter().next().or_else(|| self.find_packed(path))
    }

    /// Where a file that is only in an `.ap` archive would be if it were loose, to read with
    /// [`read_file`](crate::read_file). `None` if no archive on its way holds it.
    fn find_packed(&self, path: &str) -> Option<PathBuf> {
        let parts = parts(path)?;
        let mut found = vec![self.root.clone()];
        let mut visited = Vec::new();
        for (index, part) in parts.iter().enumerate() {
            let next = self.matching(&found, part);
            visited.push((found, index));
            found = next;
            if found.is_empty() {
                break;
            }
        }
        visited.iter().rev().find_map(|(folders, index)| {
            let rest = parts[*index..].join("/");
            folders.iter().find_map(|folder| {
                let held = self.archives(folder).iter().any(|a| a.contains(&rest));
                held.then(|| folder.join(&rest))
            })
        })
    }

    /// What is in the folder with a path relative to `Assets`, in the order of lowercase names.
    pub fn list(&self, path: &str) -> Vec<PathBuf> {
        let mut found = BTreeMap::new();
        for folder in &self.folders_at(path) {
            for (lower, names) in self.folder(folder).iter() {
                if let Some(name) = names.first() {
                    found
                        .entry(lower.clone())
                        .or_insert_with(|| folder.join(name));
                }
            }
        }
        found.into_values().collect()
    }

    /// The folders with a path relative to `Assets`: more than one if their names differ in case.
    fn folders_at(&self, path: &str) -> Vec<PathBuf> {
        let Some(parts) = parts(path) else {
            return Vec::new();
        };
        let root = vec![self.root.clone()];
        parts
            .into_iter()
            .fold(root, |folders, part| self.matching(&folders, part))
    }

    /// Everything called `name`, ignoring case, in any of the folders.
    fn matching(&self, folders: &[PathBuf], name: &str) -> Vec<PathBuf> {
        let lower = name.to_lowercase();
        let mut found = Vec::new();
        for folder in folders {
            if let Some(names) = self.folder(folder).get(&lower) {
                found.extend(names.iter().map(|name| folder.join(name)));
            }
        }
        found
    }

    /// The content of a file with a path relative to `Assets`, from the loose file if there is
    /// one, else from the `.ap` archives in the folders on its way. `None` if it is nowhere.
    /// Loose files win; of the archives in one folder the later one in name order wins, as in
    /// the game's name map (spec: formats/ap.md).
    pub fn read(&self, path: &str) -> Option<io::Result<Vec<u8>>> {
        let parts = parts(path)?;
        let mut found = vec![self.root.clone()];
        let mut visited = Vec::new();
        for (index, part) in parts.iter().enumerate() {
            let next = self.matching(&found, part);
            visited.push((found, index));
            if next.is_empty() {
                return visited.iter().rev().find_map(|(folders, index)| {
                    let rest = parts[*index..].join("/");
                    folders.iter().find_map(|folder| {
                        self.archives(folder)
                            .iter()
                            .rev()
                            .find_map(|archive| archive.read(&rest))
                    })
                });
            }
            found = next;
        }
        found.first().map(std::fs::read)
    }

    /// The archives in a folder, in name order. Ones that are damaged are left out.
    fn archives(&self, folder: &Path) -> Arc<Vec<Archive>> {
        let lock = || self.archives.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(found) = lock().get(folder) {
            return found.clone();
        }
        let listing = self.folder(folder);
        let mut names: Vec<_> = listing
            .iter()
            .filter(|(lower, _)| lower.ends_with(".ap"))
            .flat_map(|(lower, names)| names.iter().map(move |name| (lower, name)))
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

    /// The loose file of a blueprint. Its path is usually written with the ending `.xml`, whatever
    /// the file is. To read one, use [`read_blueprint`](Self::read_blueprint).
    pub fn find_blueprint(&self, provider: &str, product: &str, path: &str) -> Option<PathBuf> {
        let stem = strip_ending(path, ".xml").or(strip_ending(path, ".bin"));
        let path = format!("{provider}/{product}/{}", stem.unwrap_or(path));
        self.find(&format!("{path}.bin"))
            .or_else(|| self.find(&format!("{path}.xml")))
    }

    /// The content of a blueprint: its `.bin`, from the product's `Blueprints.pak`, a loose file
    /// or an `.ap` archive, else a `.xml`. `None` if it is not installed.
    ///
    /// The cache is used only for a blueprint whose loose file was written at the time the cache
    /// records, so the answer is always what the file itself holds.
    ///
    /// The product is in use from then on: see [`packs`](Self::packs).
    pub fn read_blueprint(
        &self,
        provider: &str,
        product: &str,
        path: &str,
    ) -> Option<io::Result<Vec<u8>>> {
        self.use_pack(provider, product);
        let stem = strip_ending(path, ".xml").or(strip_ending(path, ".bin"));
        let stem = parts(stem.unwrap_or(path))?.join("/");
        let full = format!("{provider}/{product}/{stem}");
        // `find` also returns where an archived file would be; only a loose file is read here.
        if let Some(file) = self
            .find(&format!("{full}.bin"))
            .filter(|file| file.is_file())
        {
            let cached = self.pak(provider, product).and_then(|pak| {
                let entry = pak.get(&format!("{stem}.bin"))?;
                let written = std::fs::metadata(&file).ok()?.modified().ok()?;
                (crate::file_time(written) == Some(entry.time)).then(|| entry.data.to_vec())
            });
            return Some(cached.map_or_else(|| std::fs::read(file), Ok));
        }
        // A blueprint that is only in an archive is read from there, which gives the same bytes
        // as a current cache.
        self.read(&format!("{full}.bin"))
            .or_else(|| self.read(&format!("{full}.xml")))
    }

    /// A product's blueprint cache, if it has one that can be read.
    fn pak(&self, provider: &str, product: &str) -> Option<Arc<Pak>> {
        let id = format!("{provider}/{product}").to_lowercase();
        let lock = || self.paks.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(pak) = lock().get(&id) {
            return pak.clone();
        }
        let pak = self
            .find(&format!("{id}/Blueprints.pak"))
            .and_then(|path| Pak::parse(std::fs::read(path).ok()?).ok())
            .map(Arc::new);
        lock().insert(id, pak.clone());
        pak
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
            Some(path) => {
                let phrases = self.phrases()?;
                crate::decrypt_sbn(&crate::read_file(&path).ok()?, "_.sbn", phrases)
            }
            None => crate::read_file(&self.find(&format!("{folder}/_.bin"))?).ok()?,
        };
        crate::read_pack_key(&blueprint).ok()
    }

    /// What unscrambles `_.sbn` files, read from the game beside this `Assets` folder the first
    /// time it is needed and never saved.
    fn phrases(&self) -> Option<&Phrases> {
        self.phrases
            .get_or_init(|| {
                let found = self.root.parent().and_then(Phrases::of_game);
                if found.is_none() {
                    eprintln!(
                        "the keys of add-on packs were not found in the game's plugins folder \
                         (GameManagerVC64.dll): models of scrambled packs will not load"
                    );
                }
                found
            })
            .as_ref()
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
        let mut folder = Folder::new();
        for entry in path.read_dir().into_iter().flatten().flatten() {
            let name = entry.file_name();
            let lower = name.to_string_lossy().to_lowercase();
            folder.entry(lower).or_default().push(name);
        }
        folder.values_mut().for_each(|names| names.sort());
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

/// The file `find` gives for a texture name in `season` (0 spring, 1 summer, 2 autumn, 3 winter).
/// The number in brackets, hexadecimal, says for which seasons the texture has a variant: 1, 2, 4
/// and 8 in that order. Its name ends in `_sp`, `_su`, `_au` or `_wi`
/// (spec: `formats/tgpcdx.md`). If there is no such file, it is the plain one.
pub fn find_in_season(
    name: &str,
    season: i32,
    find: impl Fn(&str) -> Option<PathBuf>,
) -> Option<PathBuf> {
    let variant = name_in_season(name, season);
    variant.and_then(|name| find(&name)).or_else(|| find(name))
}

fn name_in_season(name: &str, season: i32) -> Option<String> {
    let season = usize::try_from(season).ok()?;
    let ending = ["_sp", "_su", "_au", "_wi"].get(season)?;
    let start = name.rfind(['\\', '/']).map_or(0, |at| at + 1);
    let (number, _) = name[start..].strip_prefix('[')?.split_once(']')?;
    let digits = number.chars().map_while(|digit| digit.to_digit(16));
    // The game counts in 16 bits.
    let mask = digits.fold(0_u16, |mask, digit| mask << 4 | digit as u16);
    let (folder, file) = split_texture(name);
    let (stem, rest) = file.split_at(file.rfind('.').unwrap_or(file.len()));
    (mask & 1 << season != 0).then(|| format!("{folder}/{stem}{ending}{rest}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn textures_have_variants_for_the_seasons() {
        let assets = std::env::temp_dir().join(format!("season-{}", std::process::id()));
        let folder = assets.join("RSC/Line/textures");
        std::fs::create_dir_all(&folder).unwrap();
        for name in ["Roof", "roof_WI", "Roof_au", "Wall"] {
            std::fs::write(folder.join(format!("{name}.TgPcDx")), name).unwrap();
        }
        let library = Library::new(&assets);
        let shown = |name: &str, season: i32| {
            let find = |name: &str| library.find_texture(r"RSC\Line\models", name);
            let file = find_in_season(&format!(r"..\textures\{name}"), season, find);
            std::fs::read_to_string(file.unwrap()).unwrap()
        };
        assert_eq!(shown("[08]Roof", 3), "roof_WI");
        assert_eq!(shown("[0C]Roof", 3), "roof_WI");
        assert_eq!(shown("[0c]Roof", 2), "Roof_au");
        // The number does not have the season, though the file is there.
        assert_eq!(shown("[08]Roof", 2), "Roof");
        assert_eq!(shown("[00]Roof", 3), "Roof");
        assert_eq!(shown("Roof", 3), "Roof");
        // It has, but the file is missing.
        assert_eq!(shown("[08]Wall", 3), "Wall");
        assert_eq!(shown("[0f]Roof", -1), "Roof");
        std::fs::remove_dir_all(&assets).unwrap();
    }

    #[test]
    #[ignore = "needs the game (RAILWORKS_DIR)"]
    fn every_scrambled_pack_of_the_game_gives_its_key() {
        let game = PathBuf::from(std::env::var_os("RAILWORKS_DIR").expect("RAILWORKS_DIR"));
        let library = Library::new(game.join("Assets"));
        let mut packs = 0;
        for provider in library.list("").iter().filter(|path| path.is_dir()) {
            let provider = provider.file_name().unwrap().to_string_lossy();
            for product in library.list(&provider) {
                let product = product.file_name().unwrap().to_string_lossy();
                if library
                    .find(&format!("{provider}/{product}/_.sbn"))
                    .is_some()
                {
                    packs += 1;
                    let key = library.pack_key(&provider, &product);
                    assert!(key.is_some(), "{provider}/{product}");
                }
            }
        }
        assert!(packs > 0);
    }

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
    fn uses_the_cache_only_while_it_matches_the_file() {
        let root = std::env::temp_dir().join(format!("assets-library-pak-{}", std::process::id()));
        let folder = root.join("RSC/Line");
        std::fs::create_dir_all(&folder).unwrap();
        let written = |name: &str| {
            std::fs::write(folder.join(name), b"file").unwrap();
            let time = std::fs::metadata(folder.join(name))
                .unwrap()
                .modified()
                .unwrap();
            crate::file_time(time).unwrap()
        };
        let (same, other) = (written("same.bin"), written("changed.bin") - 1);
        // The contents differ from the files' to show which was read.
        let pak = crate::pak::tests::make_pak(&[
            ("same.bin", b"cache", same),
            ("changed.bin", b"cache", other),
            ("gone.bin", b"cache", same),
        ]);
        std::fs::write(folder.join("Blueprints.pak"), pak).unwrap();

        let library = Library::new(&root);
        let read = |path| library.read_blueprint("rsc", "line", path);
        let answers = [read("Same.xml"), read("changed.xml"), read("gone.xml")];
        std::fs::remove_dir_all(&root).unwrap();
        let [same, changed, gone] = answers.map(|answer| answer.map(Result::unwrap));
        assert_eq!(same.as_deref(), Some(b"cache".as_slice()));
        assert_eq!(changed.as_deref(), Some(b"file".as_slice()));
        assert_eq!(gone, None);
    }

    #[test]
    fn merges_folders_that_differ_only_in_case() {
        let root =
            std::env::temp_dir().join(format!("assets-library-twins-{}", std::process::id()));
        let (upper, lower) = (root.join("RSC/Line/Glows"), root.join("RSC/Line/glows"));
        std::fs::create_dir_all(&upper).unwrap();
        std::fs::create_dir_all(&lower).unwrap();
        // Nothing to merge where the file system ignores case.
        std::fs::write(upper.join("red.TgPcDx"), "red").unwrap();
        std::fs::write(lower.join("green.TgPcDx"), "green").unwrap();

        let library = Library::new(&root);
        let red = library.find("rsc/line/glows/RED.tgpcdx");
        let green = library.read("RSC/Line/Glows/green.TgPcDx");
        let listed = library.list("RSC/Line/Glows").len();
        std::fs::remove_dir_all(&root).unwrap();
        assert!(red.is_some());
        assert_eq!(green.unwrap().unwrap(), b"green");
        assert_eq!(listed, 2);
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

    #[test]
    fn the_later_archive_of_a_folder_wins() {
        let root =
            std::env::temp_dir().join(format!("assets-library-later-{}", std::process::id()));
        let folder = root.join("RSC/Line");
        std::fs::create_dir_all(&folder).unwrap();
        let first = crate::archive::tests::make_zip(&[("x.bin", b"first"), ("only1.bin", b"1")]);
        let second = crate::archive::tests::make_zip_with(&[("x.bin", b"second")], true);
        std::fs::write(folder.join("A.ap"), first).unwrap();
        std::fs::write(folder.join("B.ap"), second).unwrap();
        let library = Library::new(&root);
        let shared = library.read("RSC/Line/x.bin");
        let single = library.read("RSC/Line/only1.bin");
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(shared.unwrap().unwrap(), b"second");
        assert_eq!(single.unwrap().unwrap(), b"1");
    }

    #[test]
    fn reads_a_blueprint_that_is_only_in_an_archive() {
        let root =
            std::env::temp_dir().join(format!("assets-library-blueprint-{}", std::process::id()));
        // A loose folder that holds other files of the same kind, beside the archive.
        std::fs::create_dir_all(root.join("RSC/Line/Environment/Terrain")).unwrap();
        std::fs::write(
            root.join("RSC/Line/Environment/Terrain/Other.bin"),
            b"loose",
        )
        .unwrap();
        let zip = crate::archive::tests::make_zip(&[("Environment/Terrain/Blue.bin", b"packed")]);
        std::fs::write(root.join("RSC/Line/LineAssets.ap"), zip).unwrap();

        let library = Library::new(&root);
        let read = library.read_blueprint("RSC", "Line", r"Environment\Terrain\Blue.xml");
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(read.unwrap().unwrap(), b"packed");
    }

    #[test]
    fn finds_files_that_are_only_in_archives() {
        let root =
            std::env::temp_dir().join(format!("assets-library-packed-{}", std::process::id()));
        let folder = root.join("RSC/Line");
        std::fs::create_dir_all(folder.join("Scenery")).unwrap();
        let zip = crate::archive::tests::make_zip(&[("Scenery/Hut.GeoPcDx", b"packed")]);
        std::fs::write(folder.join("LineAssets.ap"), zip).unwrap();

        let library = Library::new(&root);
        let model = library.find_model(r"RSC\Line\Scenery\[00]hut");
        let read = model
            .as_ref()
            .map(|(path, _)| crate::read_file(path).unwrap());
        let missing = library.find_model(r"RSC\Line\Scenery\nothing");
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(read.unwrap(), b"packed");
        assert!(missing.is_none());
    }
}

//! Pictures of routes and locos, as files the player can load.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use assets::Library;
use world::BlueprintId;

/// Pictures already looked for, by what they are of. The movies ask for the same ones over and
/// over, and finding one reads folders and archives.
static FOUND: Mutex<Option<HashMap<String, Option<String>>>> = Mutex::new(None);

/// What `find` gives, from the last time if `key` was asked for before.
fn remembered(key: String, find: impl FnOnce() -> Option<String>) -> Option<String> {
    let known = |found: &Option<HashMap<_, _>>| found.as_ref()?.get(&key).cloned();
    if let Some(picture) = known(&FOUND.lock().unwrap()) {
        return picture;
    }
    let picture = find();
    let mut found = FOUND.lock().unwrap();
    let found = found.get_or_insert_default();
    found.insert(key, picture.clone());
    picture
}

/// Looks for the pictures of `vehicles` and `routes` in the background, so that they are ready
/// when a screen wants them.
pub fn prepare(assets: PathBuf, vehicles: Vec<BlueprintId>, routes: Vec<PathBuf>) {
    std::thread::spawn(move || {
        let library = Library::new(assets);
        for folder in &routes {
            route(folder);
        }
        for id in &vehicles {
            vehicle(&library, id);
        }
    });
}

/// The picture a pack has of a vehicle.
pub fn vehicle(library: &Library, id: &BlueprintId) -> Option<String> {
    let key = format!("{}/{}/{}", id.provider, id.product, id.path);
    remembered(key, || {
        let file = library.find_blueprint(&id.provider, &id.product, &id.path)?;
        file.ancestors()
            .skip(1)
            .take(3)
            .find_map(|folder| picture(folder, "LocoInformation/image.png"))
    })
}

/// The picture of the route in `folder`, or nothing.
pub fn route(folder: &Path) -> String {
    remembered(folder.display().to_string(), || {
        picture(folder, "RouteInformation/image.png")
    })
    .unwrap_or_default()
}

/// A transparent picture of one pixel, as a file.
pub fn blank() -> Option<String> {
    let cache = cache_folder()?;
    let file = cache.join("blank.png");
    std::fs::create_dir_all(&cache).ok()?;
    if !file.is_file() {
        image::RgbaImage::new(1, 1).save(&file).ok()?;
    }
    Some(file.display().to_string())
}

/// A plain square standing for an achievement's picture, which only Steam has: gold when
/// unlocked, grey when not.
pub fn badge(unlocked: bool) -> Option<String> {
    let (name, colour) = match unlocked {
        true => ("unlocked.png", [214, 170, 60, 255]),
        false => ("locked.png", [150, 150, 150, 255]),
    };
    let cache = cache_folder()?;
    let file = cache.join(name);
    if !file.is_file() {
        std::fs::create_dir_all(&cache).ok()?;
        let picture = image::RgbaImage::from_pixel(64, 64, image::Rgba(colour));
        picture.save(&file).ok()?;
    }
    Some(file.display().to_string())
}

/// Deletes the copies made here, and looks for every picture anew.
pub fn clear() {
    let files = cache_folder().and_then(|folder| std::fs::read_dir(folder).ok());
    for file in files.into_iter().flatten().flatten() {
        if file.path().extension().is_some_and(|end| end == "png") {
            let _ = std::fs::remove_file(file.path());
        }
    }
    *FOUND.lock().unwrap() = None;
}

/// Where pictures the player cannot read in place are put.
pub fn cache_folder() -> Option<PathBuf> {
    let cache = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".cache")))?;
    Some(cache.join("opentrainsim/menu-pictures"))
}

/// A picture as a file the player can load. One held in an `.ap` archive is copied out first.
fn picture(folder: &Path, name: &str) -> Option<String> {
    let file = assets::find_file(folder, name)?;
    if file.is_file() {
        return Some(file.display().to_string());
    }
    let cache = cache_folder()?;
    let mut hasher = DefaultHasher::new();
    file.hash(&mut hasher);
    let copy = cache.join(format!("{:016x}.png", hasher.finish()));
    let data = assets::read_file(&file).ok()?;
    std::fs::create_dir_all(&cache).ok()?;
    if std::fs::metadata(&copy).map_or(true, |old| old.len() != data.len() as u64) {
        // Under another name first, so that a half-written picture is never seen.
        let part = copy.with_extension("part");
        std::fs::write(&part, data).ok()?;
        std::fs::rename(&part, &copy).ok()?;
    }
    Some(copy.display().to_string())
}

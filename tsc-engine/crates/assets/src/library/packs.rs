//! The packs in use, whose blueprints the game has all loaded.
//! Spec: ../tsc-spec/specs/controls.md, "Input mappers"

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::PoisonError;

use super::{Library, parts, strip_ending};

/// The pack the game loads whole as it starts.
const CORE: (&str, &str) = ("kuju", "railsimulatorcore");

/// The folders the game loads of every pack as it starts.
const AT_START: [&str; 3] = ["PreLoad", "TemplateRoutes", "TemplateConsists"];

/// A provider's product: a folder `Assets/<provider>/<product>`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Pack {
    /// `<provider>/<product>`.
    folder: String,
    /// Whether all of it is loaded, or only what the game loads as it starts.
    whole: bool,
}

impl Library {
    /// Notes that a pack is in use: the route or scenario lists it, or something from it is
    /// placed. The game then loads all its blueprints.
    pub fn use_pack(&self, provider: &str, product: &str) {
        self.used
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert((provider.to_lowercase(), product.to_lowercase()));
    }

    /// As [`use_pack`](Self::use_pack), for the pack a file is in.
    pub fn use_pack_of(&self, file: &Path) {
        let Ok(inside) = file.strip_prefix(self.root()) else {
            return;
        };
        let mut parts = inside.iter().map(|part| part.to_string_lossy());
        if let (Some(provider), Some(product)) = (parts.next(), parts.next()) {
            self.use_pack(&provider, &product);
        }
    }

    /// The installed packs in the game's order: by provider, then product, ignoring case.
    pub fn packs(&self) -> Vec<Pack> {
        let used = self
            .used
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        let folders = |path: &str| {
            let inside = self.list(path).into_iter().filter(|path| path.is_dir());
            inside
                .filter_map(|path| Some(path.file_name()?.to_string_lossy().into_owned()))
                .collect::<Vec<_>>()
        };
        let mut packs = BTreeMap::new();
        for provider in folders("") {
            for product in folders(&provider) {
                let id = (provider.to_lowercase(), product.to_lowercase());
                let whole = used.contains(&id) || (id.0.as_str(), id.1.as_str()) == CORE;
                let folder = format!("{provider}/{product}");
                packs.insert(id, Pack { folder, whole });
            }
        }
        packs.into_values().collect()
    }

    /// The path and content of each blueprint the game has loaded of a pack, in the order it
    /// loads them. Files that cannot be read are left out.
    pub fn blueprints_of(&self, pack: &Pack) -> impl Iterator<Item = (String, Vec<u8>)> {
        // The pack's key comes first, still scrambled here.
        let mut paths: Vec<_> = self
            .list(&pack.folder)
            .iter()
            .filter_map(|path| path.file_name()?.to_str())
            .filter(|name| strip_ending(name, ".sbn").is_some())
            .map(|name| format!("{}/{name}", pack.folder))
            .collect();
        for folder in AT_START {
            paths.extend(self.blueprints_below(&format!("{}/{folder}", pack.folder)));
        }
        if pack.whole {
            let rest = self.blueprints_below(&pack.folder);
            let early: Vec<_> = paths.iter().map(|path| path.to_lowercase()).collect();
            paths.extend(
                rest.into_iter()
                    .filter(|path| !early.contains(&path.to_lowercase())),
            );
        }
        paths
            .into_iter()
            .filter_map(|path| Some((self.read(&path)?.ok()?, path)))
            .map(|(bytes, path)| (path, bytes))
    }

    /// The paths of the `.bin` files at any depth below a folder, loose and in archives, in the
    /// order Windows lists them: by name, what is in a folder at the place of the folder.
    fn blueprints_below(&self, folder: &str) -> Vec<String> {
        let mut found = Found::default();
        let above = parts(folder).unwrap_or_default();
        for depth in 0..above.len() {
            self.add_archived(&above[..depth].join("/"), &mut found);
        }
        self.add_below(folder, &mut found);
        let within = sort_key(folder);
        found
            .into_iter()
            .filter(|(key, _)| key.starts_with(&within))
            .map(|(_, path)| path)
            .collect()
    }

    fn add_below(&self, folder: &str, found: &mut Found) {
        for path in self.list(folder) {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            let inside = format!("{folder}/{name}");
            if path.is_dir() {
                self.add_below(&inside, found);
            } else {
                add(inside, found);
            }
        }
        self.add_archived(folder, found);
    }

    /// Adds what the archives in a folder hold.
    fn add_archived(&self, folder: &str, found: &mut Found) {
        for real in self.folders_at(folder) {
            for archive in self.archives(&real).iter() {
                for name in archive.names() {
                    add(format!("{folder}/{name}"), found);
                }
            }
        }
    }
}

/// Paths by their [`sort_key`].
type Found = BTreeMap<Vec<String>, String>;

fn add(path: String, found: &mut Found) {
    if strip_ending(&path, ".bin").is_some() {
        found.entry(sort_key(&path)).or_insert(path);
    }
}

/// Windows compares names in capitals, which puts `_` behind the letters.
fn sort_key(path: &str) -> Vec<String> {
    let parts = parts(path).unwrap_or_default();
    parts.iter().map(|part| part.to_uppercase()).collect()
}

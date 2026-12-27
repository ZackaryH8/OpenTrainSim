//! The trains a pack ships, found from `Assets/<provider>/<product>/PreLoad`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use assets::Library;
use world::{
    BlueprintId, ConsistBlueprint, EngineSimBlueprint, Error, GroupMetadata, Traction,
    VehicleBlueprint,
};

use crate::loader::Result;

/// The bits of [`Choice::filters`], as the menus use them: engine types, then
/// continents, then eras (`tsc-spec/specs/menus.md`).
pub mod tag {
    pub const STEAM: u32 = 128;
    pub const DIESEL: u32 = 256;
    pub const ELECTRIC: u32 = 512;
    pub const AFRICA: u32 = 1;
    pub const ASIA: u32 = 2;
    pub const AUSTRALIA: u32 = 4;
    pub const EUROPE: u32 = 8;
    pub const NORTH_AMERICA: u32 = 16;
    pub const SOUTH_AMERICA: u32 = 32;
    pub const OTHER: u32 = 64;
    pub const HISTORIC: u32 = 1024;
    pub const HERITAGE: u32 = 2048;
    pub const MODERN: u32 = 4096;
    /// What a train no pack describes is given: every era, and the "other" continent.
    pub const UNDESCRIBED: u32 = OTHER | HISTORIC | HERITAGE | MODERN;
}

/// A train to pick from a menu.
#[derive(Debug, Clone, PartialEq)]
pub struct Choice {
    pub name: String,
    /// The loco group TSC lists it under (the consist's `LocoName`); the name if it has none.
    pub group: String,
    /// `Electric`, `Diesel` or `Steam`: the consist's `EngineType`, unless that says steam and
    /// the engine is not.
    pub engine_type: String,
    /// The [`tag`] bits of the whole group, which is what the filters look at.
    pub filters: u32,
    /// The consist's `.bin`.
    pub file: PathBuf,
}

/// One vehicle of an expanded train.
#[derive(Debug, Clone, PartialEq)]
pub struct Placed {
    /// An engine, not a wagon or a tender.
    pub engine: bool,
    pub blueprint: PathBuf,
    /// The model to draw, if the pack has it.
    pub model: Option<PathBuf>,
    pub flipped: bool,
    /// Metres between its couplers.
    pub length: f32,
    /// Metres its model's origin lies behind the middle of that length, the way it faces.
    pub origin: f32,
    /// The running number a scenario gave it.
    pub number: Option<String>,
    /// What a scenario has in it: whether its freight is loaded, and the level of each hold.
    pub cargo: Option<(bool, Vec<f32>)>,
    /// An engine that a scenario has out of use.
    pub disabled: bool,
}

/// An expanded train, front to back.
#[derive(Debug, Clone, PartialEq)]
pub struct Train {
    pub vehicles: Vec<Placed>,
    /// Index into `vehicles` of the one the player drives.
    pub driver: usize,
}

/// Every train in the installed packs, by name, but those whose `engine_type` is in `leave_out`.
pub fn list(library: &Library, leave_out: &[&str]) -> Vec<Choice> {
    let root = library.root();
    let mut choices = Vec::new();
    let mut described = Vec::new();
    for provider in folders(library, "") {
        for product in folders(library, &relative(root, &provider, "")) {
            for file in library.list(&relative(root, &product, "PreLoad")) {
                if !file
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("bin"))
                {
                    continue;
                }
                let Ok(bytes) = assets::read_file(&file) else {
                    continue;
                };
                let mut consist = match ConsistBlueprint::read(&bytes) {
                    Ok(consist) => consist,
                    Err(Error::WrongRoot(_)) => {
                        described.extend(world::read_group_metadata(&bytes).unwrap_or_default());
                        continue;
                    }
                    Err(_) => continue,
                };
                // Pieces of trains have no name or power of their own.
                if consist.name.is_empty() || consist.entries.is_empty() {
                    continue;
                }
                // Some packs leave the label at `Steam` (all the AP Class 317's trains).
                if consist.engine_type == "Steam"
                    && let Some(real) = driven_engine_type(library, &file)
                {
                    consist.engine_type = real.to_owned();
                }
                if leave_out.contains(&consist.engine_type.as_str()) {
                    continue;
                }
                let group = if consist.loco_name.is_empty() {
                    consist.name.clone()
                } else {
                    consist.loco_name
                };
                choices.push(Choice {
                    name: consist.name,
                    group,
                    engine_type: consist.engine_type,
                    filters: 0,
                    file,
                });
            }
        }
    }
    describe(library, &mut choices, &described);
    choices.sort_by_key(|choice| (choice.group.to_lowercase(), choice.name.to_lowercase()));
    choices
}

/// Gives each train the group name its pack's metadata has for it, and each group its filters.
fn describe(library: &Library, choices: &mut [Choice], described: &[GroupMetadata]) {
    let file = |id: &BlueprintId| {
        let found = library.find_blueprint(&id.provider, &id.product, &id.path)?;
        Some(found.to_string_lossy().to_lowercase())
    };
    let by_vehicle: HashMap<String, &GroupMetadata> = described
        .iter()
        .filter_map(|entry| Some((file(&entry.vehicle)?, entry)))
        .collect();
    let found: Vec<Option<&GroupMetadata>> = choices
        .iter()
        .map(|choice| {
            // ASSUMPTION(Q112): the blueprint a consist is looked up by is its driven vehicle's.
            let consist = read_consist(&choice.file).ok()?;
            let entry = consist.entries.get(consist.driving_engine);
            let direct = entry
                .and_then(|entry| file(&entry.blueprint))
                .and_then(|key| by_vehicle.get(&key));
            direct.copied().or_else(|| {
                // The driven vehicle may be inside a fragment.
                let train = open(library, &choice.file).ok()?;
                let driven = &train.vehicles[train.driver].blueprint;
                by_vehicle
                    .get(&driven.to_string_lossy().to_lowercase())
                    .copied()
            })
        })
        .collect();
    for (choice, entry) in choices.iter_mut().zip(&found) {
        if let Some(entry) = entry.filter(|entry| !entry.group.is_empty()) {
            choice.group.clone_from(&entry.group);
        }
    }
    let mut groups: HashMap<String, (u32, bool)> = HashMap::new();
    for (choice, entry) in choices.iter().zip(&found) {
        let (tags, has_metadata) = groups.entry(choice.group.to_lowercase()).or_default();
        *tags |= match choice.engine_type.as_str() {
            "Steam" => tag::STEAM,
            "Electric" => tag::ELECTRIC,
            _ => tag::DIESEL,
        };
        match entry {
            // Only a group's first described train adds what its metadata says.
            Some(entry) if !*has_metadata => {
                *tags |= entry.filters;
                *has_metadata = true;
            }
            Some(_) => {}
            None => *tags |= tag::UNDESCRIBED,
        }
    }
    for choice in choices {
        choice.filters = groups[&choice.group.to_lowercase()].0;
    }
}

/// What the engine simulation of a train's driven vehicle runs on, if it is electric or diesel.
fn driven_engine_type(library: &Library, file: &Path) -> Option<&'static str> {
    let train = open(library, file).ok()?;
    let bytes = assets::read_file(&train.vehicles[train.driver].blueprint).ok()?;
    let id = VehicleBlueprint::read(&bytes).ok()?.engine_simulation?;
    let bytes = library
        .read_blueprint(&id.provider, &id.product, &id.path)?
        .ok()?;
    match EngineSimBlueprint::read(&bytes).ok()?.traction {
        Traction::Electric { .. } => Some("Electric"),
        Traction::Diesel { .. } | Traction::Geared { .. } => Some("Diesel"),
        Traction::Other(_) => None,
    }
}

fn folders(library: &Library, of: &str) -> Vec<PathBuf> {
    let mut found = library.list(of);
    found.retain(|path| path.is_dir());
    found
}

/// `folder`/`name` as a path relative to `root` for [`Library::find`].
fn relative(root: &Path, folder: &Path, name: &str) -> String {
    let inside = folder.strip_prefix(root).unwrap_or(folder);
    format!("{}/{name}", inside.to_string_lossy())
}

/// Reads a train's file and everything it names, down to the vehicles.
pub fn open(library: &Library, file: &Path) -> Result<Train> {
    let consist = read_consist(file)?;
    let mut vehicles = Vec::new();
    for entry in &consist.entries {
        expand(library, &entry.blueprint, entry.flipped, &mut vehicles, 0)?;
    }
    if vehicles.is_empty() {
        return Err(format!("{} has no vehicles", file.display()).into());
    }
    let driver = consist.driving_engine.min(vehicles.len() - 1);
    Ok(Train { vehicles, driver })
}

/// The vehicles of a train a scenario has placed.
pub fn placed(library: &Library, consist: &world::Consist) -> Result<Train> {
    let mut vehicles = Vec::new();
    for vehicle in &consist.vehicles {
        let id = vehicle
            .entity
            .blueprint
            .as_ref()
            .ok_or_else(|| format!("{} has no blueprint", vehicle.entity.name))?;
        expand(library, id, vehicle.flipped, &mut vehicles, 0)?;
        if let Some(placed) = vehicles.last_mut() {
            placed.number = Some(vehicle.number.trim_end().to_owned());
            placed.cargo = Some((vehicle.loaded, vehicle.cargo.clone()));
            placed.disabled = vehicle.disabled;
        }
    }
    if vehicles.is_empty() {
        return Err("the train has no vehicles".into());
    }
    let driver = consist
        .driven_vehicle()
        .unwrap_or(0)
        .min(vehicles.len() - 1);
    Ok(Train { vehicles, driver })
}

fn read_consist(file: &Path) -> Result<ConsistBlueprint> {
    let bytes = assets::read_file(file).map_err(|error| format!("{}: {error}", file.display()))?;
    Ok(ConsistBlueprint::read(&bytes).map_err(|error| format!("{}: {error}", file.display()))?)
}

/// Adds a vehicle, or the vehicles of a fragment, to the end of `into`.
fn expand(
    library: &Library,
    id: &BlueprintId,
    flipped: bool,
    into: &mut Vec<Placed>,
    depth: usize,
) -> Result<()> {
    let file = library
        .find_blueprint(&id.provider, &id.product, &id.path)
        .ok_or_else(|| {
            format!(
                "{}/{}/{} is not installed",
                id.provider, id.product, id.path
            )
        })?;
    let bytes = assets::read_file(&file).map_err(|error| format!("{}: {error}", file.display()))?;
    match ConsistBlueprint::read(&bytes) {
        Ok(fragment) if depth < 4 => {
            let mut inner = Vec::new();
            for entry in &fragment.entries {
                expand(
                    library,
                    &entry.blueprint,
                    entry.flipped,
                    &mut inner,
                    depth + 1,
                )?;
            }
            // ASSUMPTION(Q23): a flipped fragment is the same cars turned end for end.
            if flipped {
                inner.reverse();
                for vehicle in &mut inner {
                    vehicle.flipped = !vehicle.flipped;
                }
            }
            into.extend(inner);
            Ok(())
        }
        Ok(_) => Err("fragments inside fragments go too deep".into()),
        Err(Error::WrongRoot(_)) => {
            let vehicle = VehicleBlueprint::read(&bytes)
                .map_err(|error| format!("{}: {error}", file.display()))?;
            let model = library.find_model(&vehicle.geometry).map(|(path, _)| path);
            into.push(Placed {
                engine: vehicle.engine,
                blueprint: file,
                model,
                flipped,
                length: (vehicle.front_pivot - vehicle.back_pivot).abs().max(1.0),
                origin: vehicle.origin_behind_middle(),
                number: None,
                cargo: None,
                disabled: false,
            });
            Ok(())
        }
        Err(error) => Err(format!("{}: {error}", file.display()).into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assets() -> String {
        world::install_dir().join("Assets").display().to_string()
    }

    /// The AP Class 317's trains say `Steam` but are electric. Needs the game.
    #[test]
    #[ignore = "needs the game's files"]
    fn trains_wrongly_marked_steam_are_offered() {
        let started = std::time::Instant::now();
        let library = Library::new(assets());
        let all = list(&library, &[]);
        println!("{} trains in {:?}", all.len(), started.elapsed());
        for kind in ["Electric", "Diesel", "Steam"] {
            let mut groups: Vec<_> = all
                .iter()
                .filter(|t| t.engine_type == kind)
                .map(|t| t.group.as_str())
                .collect();
            groups.dedup();
            println!("{kind}: {groups:?}");
        }
        for t in &all {
            println!("{:#06x} {} | {}", t.filters, t.group, t.name);
        }
        let offered = list(&library, &["Steam"]);
        let units: Vec<_> = offered
            .iter()
            .filter(|t| t.group == "AP Class 317")
            .collect();
        assert!(!units.is_empty());
        assert!(units.iter().all(|t| t.engine_type == "Electric"));
        println!("{} Class 317 trains", units.len());
    }

    /// Needs the game: `cargo test -p viewer -- --ignored`.
    #[test]
    #[ignore = "needs the game's files"]
    fn installed_trains_expand() {
        let library = Library::new(assets());
        let trains = list(&library, &["Steam"]);
        assert!(trains.len() > 50, "{} trains", trains.len());
        let mut failed = 0;
        for choice in &trains {
            match open(&library, &choice.file) {
                Ok(train) => assert!(train.driver < train.vehicles.len()),
                Err(error) => {
                    failed += 1;
                    println!("{}: {error}", choice.name);
                }
            }
        }
        println!("{} trains, {failed} did not open", trains.len());
        let mut groups: Vec<_> = trains.iter().map(|t| t.group.as_str()).collect();
        groups.dedup();
        println!("{} loco groups: {groups:?}", groups.len());
        assert!(groups.len() < trains.len(), "no train shares a group");
        let nine = trains
            .iter()
            .find(|t| t.name.contains("GreyYellow (9 Cars)"))
            .unwrap();
        let train = open(&library, &nine.file).unwrap();
        assert_eq!(train.vehicles.len(), 9);
        assert!(train.vehicles.iter().all(|v| v.model.is_some()));
    }
}

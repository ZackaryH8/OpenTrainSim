//! Reads a vehicle's blueprint and builds its car: number text, input mapper, wheels.

use world::Hold;

use super::*;

pub(super) fn vehicle_number(
    library: &Library,
    list: &Option<String>,
    usage: &mut HashMap<String, Vec<u32>>,
    seed: &mut u32,
) -> Option<String> {
    let list = list.as_deref()?;
    let path = format!("{}.dcsv", list.replace('\\', "/"));
    let Some(bytes) = library.read(&path) else {
        eprintln!("numbering list not found: {path}");
        return None;
    };
    let bytes = match bytes {
        Ok(bytes) => bytes,
        Err(error) => {
            eprintln!("numbering list {path}: {error}");
            return None;
        }
    };
    let numbers = match world::read_numbering_list(&bytes) {
        Ok(numbers) => numbers,
        Err(error) => {
            eprintln!("numbering list {path}: {error}");
            return None;
        }
    };
    if numbers.is_empty() {
        return None;
    }

    let counts = usage
        .entry(list.replace('\\', "/").to_lowercase())
        .or_insert_with(|| vec![0; numbers.len()]);
    if counts.len() != numbers.len() {
        *counts = vec![0; numbers.len()];
    }
    let least_used = *counts.iter().min()?;
    let candidates: Vec<usize> = counts
        .iter()
        .enumerate()
        .filter_map(|(index, &count)| (count == least_used).then_some(index))
        .collect();

    // Match the game's rand() % candidate_count tie-break (MSVC CRT LCG).
    *seed = seed.wrapping_mul(214013).wrapping_add(2531011);
    let random = (*seed >> 16) & 0x7fff;
    let selected = candidates[random as usize % candidates.len()];
    counts[selected] = counts[selected].saturating_add(1);
    Some(numbers[selected].clone())
}

/// The mapper file for the driver's difficulty level, Expert unless the vehicle has no Expert
/// mapper (then the nearest level that has one). Looked for first beside the vehicle in an
/// `InputMapper(s)` folder, directly or under `CommonResource`, and in the core folder.
pub(super) fn find_mapper(
    library: &Library,
    blueprint: &Path,
    names: &[String; 3],
) -> Option<InputMapper> {
    // The blueprint lists stop-and-go, intermediate, expert. The player is an expert, and the game
    // has a mapper for vehicles that name none (spec: controls, "Input mappers").
    let [_, _, expert] = names;
    let name = if expert.is_empty() {
        "Default_Expert"
    } else {
        expert
    };
    let mut folders = Vec::new();
    let mut folder = blueprint.parent();
    while let Some(dir) = folder {
        if let Ok(inside) = dir.strip_prefix(library.root()) {
            let inside = inside.to_string_lossy();
            for mapper_dir in ["InputMapper", "InputMappers"] {
                folders.push(format!("{inside}/{mapper_dir}"));
                folders.push(format!("{inside}/CommonResource/{mapper_dir}"));
            }
        }
        folder = dir.parent();
    }
    folders.push("Kuju/RailSimulatorCore/InputMappers".to_owned());
    let file = folders
        .iter()
        .find_map(|dir| library.find(&format!("{dir}/{name}.bin")))
        .or_else(|| find_mapper_in_pack(library, blueprint, name))?;
    let bytes = assets::read_file(&file).ok()?;
    InputMapper::read(&bytes)
        .map_err(|error| eprintln!("{}: {error}", file.display()))
        .ok()
}

/// A mapper kept elsewhere in the same pack, such as `Class365/AP/InputMappers` for a livery in
/// `Class365/NSE_AP`, or in a file with another name: the Class 317's `317_AP` is in `317.bin`.
/// The game looks through every loaded blueprint for the mapper's own `RemapperName` (IDA:
/// `iInputMapper::FindInputMapper`; spec: controls, "Input mappers"). Here the vehicle's pack is
/// searched first, then the others of its provider: their `InputMapper(s)` folders, and after
/// them any blueprint, as a pack may keep its mapper in any folder.
pub(super) fn find_mapper_in_pack(
    library: &Library,
    blueprint: &Path,
    name: &str,
) -> Option<PathBuf> {
    fn search(dir: &Path, name: &str, depth: usize) -> Option<PathBuf> {
        let mut files = Vec::new();
        mapper_files(dir, depth, &mut files);
        let named = |file: &&PathBuf| {
            file.file_stem()
                .is_some_and(|stem| stem.to_string_lossy().eq_ignore_ascii_case(name))
        };
        let holds = |file: &&PathBuf| {
            assets::read_file(file)
                .ok()
                .and_then(|bytes| InputMapper::read(&bytes).ok())
                .is_some_and(|mapper| mapper.name == name)
        };
        files
            .iter()
            .find(named)
            .or_else(|| files.iter().find(holds))
            .cloned()
    }
    /// A mapper in whatever folder. Only the name inside it counts.
    fn search_everywhere(dir: &Path, name: &str, depth: usize) -> Option<PathBuf> {
        let mut entries: Vec<_> = std::fs::read_dir(dir)
            .ok()?
            .flatten()
            .map(|entry| entry.path())
            .collect();
        entries.sort();
        // A look at the bytes first: most blueprints are no mappers.
        let holds = |file: &&PathBuf| {
            file.extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("bin"))
                && assets::read_file(file).ok().is_some_and(|bytes| {
                    bytes
                        .windows(MAPPER_CLASS.len())
                        .any(|window| window == MAPPER_CLASS)
                        && InputMapper::read(&bytes).is_ok_and(|mapper| mapper.name == name)
                })
        };
        if let Some(file) = entries.iter().filter(|path| path.is_file()).find(holds) {
            return Some(file.clone());
        }
        let depth = depth.checked_sub(1)?;
        entries
            .iter()
            .filter(|path| path.is_dir())
            .find_map(|path| search_everywhere(path, name, depth))
    }
    let inside = blueprint.strip_prefix(library.root()).ok()?;
    let mut parts = inside.components();
    let provider = library.root().join(parts.next()?);
    let pack = provider.join(parts.next()?);
    // A pack may name a mapper of another by the same provider (the Class 465 pack's Class 365s
    // use `365_AP` of the ECMLS pack).
    let others = || {
        std::fs::read_dir(&provider)
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.path())
            .filter(|other| *other != pack && other.is_dir())
    };
    search(&pack, name, 6)
        .or_else(|| others().find_map(|other| search(&other, name, 6)))
        .or_else(|| search_everywhere(&pack, name, 6))
        .or_else(|| others().find_map(|other| search_everywhere(&other, name, 6)))
}

/// What every mapper blueprint names its class, in the binary and the XML form.
const MAPPER_CLASS: &[u8] = b"cInputMapperBlueprint";

/// The files in every `InputMapper(s)` folder at most `depth` folders below `dir`, in name order.
fn mapper_files(dir: &Path, depth: usize, files: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut inside: Vec<_> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect();
    inside.sort();
    for path in inside {
        let folder = path.file_name().unwrap_or_default().to_string_lossy();
        if ["inputmapper", "inputmappers"].contains(&folder.to_lowercase().as_str()) {
            let mut found: Vec<_> = std::fs::read_dir(&path)
                .into_iter()
                .flatten()
                .flatten()
                .map(|entry| entry.path())
                .filter(|file| {
                    file.extension()
                        .is_some_and(|e| e.eq_ignore_ascii_case("bin"))
                })
                .collect();
            found.sort();
            files.append(&mut found);
        } else if depth > 0 {
            mapper_files(&path, depth - 1, files);
        }
    }
}

/// The bogies of a vehicle that can be read.
fn bogies_of(library: &Library, blueprint: &VehicleBlueprint) -> Vec<world::BogieBlueprint> {
    let mut bogies = Vec::new();
    for bogie in &blueprint.bogies {
        let id = &bogie.blueprint;
        let Some(bytes) = library.read_blueprint(&id.provider, &id.product, &id.path) else {
            continue;
        };
        let bytes = bytes.map_err(|e| e.to_string());
        match bytes.and_then(|bytes| world::BogieBlueprint::read(&bytes).map_err(|e| e.to_string()))
        {
            Ok(bogie) => bogies.push(bogie),
            Err(error) => eprintln!("{}: {error}", id.path),
        }
    }
    bogies
}

/// The wheel nodes of a vehicle's bogies, with their radii.
pub(super) fn wheels_of(library: &Library, blueprint: &VehicleBlueprint) -> Vec<(String, f32)> {
    bogies_of(library, blueprint)
        .into_iter()
        .flat_map(|bogie| bogie.axles)
        .filter(|axle| !axle.node.is_empty() && axle.radius > 0.001)
        .map(|axle| (axle.node, axle.radius))
        .collect()
}

/// One vehicle's physics, with its blueprint for the controls.
pub(super) fn open_car(
    library: &Library,
    path: &Path,
) -> Result<(Car, VehicleBlueprint, Option<String>, Stores, Dials)> {
    let read = |path: &Path| {
        assets::read_file(path).map_err(|error| format!("{}: {error}", path.display()))
    };
    let bytes = read(path)?;
    let vehicle =
        VehicleBlueprint::read(&bytes).map_err(|error| format!("{}: {error}", path.display()))?;
    let mut stores = Stores {
        holds: Hold::read_all(&bytes).unwrap_or_default(),
        fuel: world::FuelUse::default(),
    };
    let mut car = Car {
        mass: vehicle.mass,
        cargo: 0.0,
        resistance: Resistance {
            drag: vehicle.drag,
            rolling: vehicle.rolling_friction,
        },
        brake: physics::DEFAULT_BRAKE,
        brake_gear: None,
        loco_gear: None,
        // A loco brake lever nobody drives sits at its default.
        loco_lever: vehicle
            .controls
            .iter()
            .find(|setting| setting.name == "EngineBrakeControl")
            .map(|setting| controls::read_brake_lever(setting, setting.limit(setting.default))),
        dynamic_brake: None,
        power_cut: None,
        anti_slip_pressure: 0.0,
        engine: None,
        powered: true,
        reversed: false,
    };
    // Coaches and wagons hold their brakes in their own blueprint.
    fit_brakes(&mut car, &vehicle.brakes, None, false);
    if let Some(brake) = vehicle
        .brakes
        .air
        .as_ref()
        .or(vehicle.brakes.vacuum.as_ref())
    {
        car.brake = brake.max_force_percent / 100.0;
    }
    let mut sim_script = None;
    let mut dials = Dials::default();
    if let Some(id) = &vehicle.engine_simulation {
        // With no bogie to read, assume it pulls rather than strand the train.
        let bogies = bogies_of(library, &vehicle);
        car.powered = bogies.is_empty() || bogies.iter().any(|bogie| bogie.powered);
        let bytes = library
            .read_blueprint(&id.provider, &id.product, &id.path)
            .ok_or_else(|| format!("the engine simulation {} is not installed", id.path))?
            .map_err(|error| format!("{}: {error}", id.path))?;
        let simulation =
            EngineSimBlueprint::read(&bytes).map_err(|error| format!("{}: {error}", id.path))?;
        let curve = |name: &str| -> Result<Curve> {
            if name.is_empty() {
                return Ok(Curve::new(Vec::new()));
            }
            let file = library
                .find(&format!("{name}.dcsv"))
                .ok_or_else(|| format!("the curve {name} is not installed"))?;
            let points = read_curve(&read(&file)?)
                .map_err(|error| format!("{}: {error}", file.display()))?;
            Ok(Curve::new(points))
        };
        sim_script = simulation.script.clone();
        stores.fuel = simulation.fuel;
        dials = Dials {
            max_current: simulation.max_current,
            current_limit: curve(&simulation.current_limit)?,
            units: simulation.power_units.clone(),
        };
        if let Some(percent) = simulation.brake_percent {
            car.brake = percent / 100.0;
        }
        // The engine simulation's brakes, or the vehicle's own where it has none.
        let brakes = if simulation.brakes == world::BrakeBlueprints::default() {
            &vehicle.brakes
        } else {
            &simulation.brakes
        };
        fit_brakes(&mut car, brakes, simulation.air_system.as_ref(), true);
        if let Some(dynamic) = &simulation.dynamic_brake {
            car.dynamic_brake = Some(physics::DynamicBrake::new(
                dynamic.delay,
                physics::KILONEWTONS_PER_POUND_FORCE * 1000.0 * dynamic.max_force,
                curve(&dynamic.effort_by_speed)?,
            ));
        }
        car.power_cut = Some(simulation.power_cut_pressure).filter(|&pressure| pressure > 0.0);
        car.anti_slip_pressure = simulation.anti_slip_pressure;
        match simulation.traction {
            Traction::Electric {
                max_force,
                max_speed,
                force_by_speed,
            } => {
                car.engine = Some(Engine::Electric(Electric {
                    max_force,
                    max_speed,
                    force_by_speed: curve(&force_by_speed)?,
                }));
            }
            Traction::Diesel {
                max_force,
                max_speed,
                power,
                has_thyristor_control,
                time_to_max_force,
                force_by_speed,
                force_by_throttle,
            } => {
                car.engine = Some(Engine::Diesel(Diesel {
                    max_force,
                    max_speed,
                    power,
                    thyristor: has_thyristor_control,
                    time_to_max_force,
                    force_by_speed: curve(&force_by_speed)?,
                    force_by_throttle: curve(&force_by_throttle)?,
                }));
            }
            Traction::Geared {
                max_force,
                max_continuous_force,
                max_speed,
                has_thyristor_control,
                time_to_max_force,
                force_by_throttle,
                gear_proportion,
                units,
            } => {
                let units = units
                    .into_iter()
                    .map(|unit| {
                        let gears = unit
                            .gears
                            .into_iter()
                            .map(|(top_speed, effort)| physics::Gear { top_speed, effort })
                            .collect();
                        physics::GearUnit::new(
                            unit.idle_rpm,
                            unit.max_rpm,
                            unit.rpm_change_per_second,
                            gears,
                        )
                    })
                    .collect();
                car.engine = Some(Engine::Geared(physics::Geared::new(
                    max_force,
                    max_continuous_force,
                    max_speed,
                    has_thyristor_control,
                    time_to_max_force,
                    curve(&force_by_throttle)?,
                    curve(&gear_proportion)?,
                    units,
                )));
            }
            Traction::Other(class) => {
                eprintln!("{class} is not done yet: this vehicle has no power");
            }
        }
    }
    Ok((car, vehicle, sim_script, stores, dials))
}

/// A script's path, which starts at the game's folder, as a path in `Assets`.
pub(crate) fn in_assets(path: &str) -> String {
    let path = path.replace('\\', "/");
    match path.split_once('/') {
        Some((root, rest)) if root.eq_ignore_ascii_case("Assets") => rest.to_string(),
        _ => path,
    }
}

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
    let random = next_random(seed);
    let selected = candidates[random as usize % candidates.len()];
    counts[selected] = counts[selected].saturating_add(1);
    Some(numbers[selected].clone())
}

/// The next of the game's random numbers, 0 to 0x7fff (`rand` of the MSVC runtime).
pub(super) fn next_random(seed: &mut u32) -> u32 {
    *seed = seed.wrapping_mul(214_013).wrapping_add(2_531_011);
    (*seed >> 16) & 0x7fff
}

/// The mapper for the driver's difficulty level, which is always Expert here.
///
/// The game looks through the blueprints of every pack in use for the name inside the mapper,
/// first with the player's language behind it. The mapper's folder and file name do not matter
/// (spec: controls, "Input mappers").
/// `known` keeps the mappers of each pack: going through all its blueprints takes long.
pub(super) fn find_mapper(
    library: &Library,
    names: &[String; 3],
    known: &mut HashMap<assets::Pack, Mappers>,
) -> Option<InputMapper> {
    // The blueprint lists stop-and-go, intermediate, expert. The game has a mapper for vehicles
    // that name none.
    let [_, _, expert] = names;
    let name = if expert.is_empty() {
        "Default_Expert"
    } else {
        expert
    };
    let packs = library.packs();
    for pack in &packs {
        if !known.contains_key(pack) {
            known.insert(pack.clone(), mappers_of(library, pack));
        }
    }
    let packs: Vec<_> = packs.iter().filter_map(|pack| known.get(pack)).collect();
    choose_mapper(&packs, &format!("{name}_{LANGUAGE}"))
        .or_else(|| choose_mapper(&packs, name))
        .cloned()
}

/// What the game's `GetLanguage` gives for English, the language of everything here.
const LANGUAGE: &str = "en";

/// The mappers of a pack in the order the game loads them, each with whether it is the pack's
/// very first blueprint.
pub(super) type Mappers = Vec<(bool, InputMapper)>;

fn mappers_of(library: &Library, pack: &assets::Pack) -> Mappers {
    /// What every mapper names its class, in the binary and the XML form.
    const CLASS: &[u8] = b"cInputMapperBlueprint";
    library
        .blueprints_of(pack)
        .enumerate()
        // A look at the bytes first: most blueprints are no mappers.
        .filter(|(_, (_, bytes))| bytes.windows(CLASS.len()).any(|window| window == CLASS))
        .filter_map(|(index, (path, bytes))| {
            InputMapper::read(&bytes)
                .map_err(|error| eprintln!("{path}: {error}"))
                .ok()
                .map(|mapper| (index == 0, mapper))
        })
        .collect()
}

/// The first mapper with the name, case included. The game does not stop there: of every later
/// pack it still looks at the first blueprint, and takes that if it is a mapper with the name.
fn choose_mapper<'a>(packs: &[&'a Mappers], name: &str) -> Option<&'a InputMapper> {
    packs.iter().fold(None, |found, mappers| {
        mappers
            .iter()
            .find(|(first, mapper)| mapper.name == name && (*first || found.is_none()))
            .map(|(_, mapper)| mapper)
            .or(found)
    })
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
        loco_lever: None,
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
            max_power: simulation.max_power,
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
                let automatic = units.first().is_none_or(|unit| unit.automatic);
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
                let mut geared = physics::Geared::new(
                    max_force,
                    max_continuous_force,
                    max_speed,
                    has_thyristor_control,
                    time_to_max_force,
                    curve(&force_by_throttle)?,
                    curve(&gear_proportion)?,
                    units,
                );
                geared.automatic = automatic;
                car.engine = Some(Engine::Geared(geared));
            }
            Traction::Other(class) => {
                eprintln!("{class} is not done yet: this vehicle has no power");
            }
        }
    }
    // A loco brake lever nobody drives sits at its default.
    car.loco_lever = vehicle
        .controls
        .iter()
        .find(|setting| setting.name == car.loco_brake_control())
        .map(|setting| controls::read_brake_lever(setting, setting.limit(setting.default)));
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

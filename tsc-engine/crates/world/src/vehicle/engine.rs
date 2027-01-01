//! Reading the engine simulation of a blueprint: electric, diesel and geared.

use super::*;

impl EngineSimBlueprint {
    pub fn read(bytes: &[u8]) -> Result<Self, Error> {
        read(bytes, |root| {
            let simulation = root.expect("cBlueprintLoader")?.object("Blueprint")?;
            let system = simulation
                .object("EngineSimComponent")?
                .object("SubSystem")?;
            let traction = if system.class() == "EngineSimulation::cElectricSubSystemBlueprint" {
                Traction::Electric {
                    max_force: system.f32("MaxForce")?,
                    max_speed: system.f32("MaxSpeed")?,
                    force_by_speed: system
                        .object("TractiveForceVSpeed")?
                        .text("CsvFile")?
                        .to_owned(),
                }
            } else if matches!(
                system.class(),
                "EngineSimulation::cDieselHydraulicSubSystemBlueprint"
                    | "EngineSimulation::cDieselGearedSubSystemBlueprint"
            ) {
                let curve = |field: &'static str| {
                    system
                        .find(field)
                        .and_then(|container| container.find_text("CsvFile"))
                        .unwrap_or_default()
                        .to_owned()
                };
                Traction::Geared {
                    max_force: system.f32("MaxForce")?,
                    max_continuous_force: system.find_f32("MaxContinuousForce").unwrap_or(0.0),
                    max_speed: system.f32("MaxSpeed")?,
                    has_thyristor_control: system.flag("HasThyristorControl"),
                    time_to_max_force: system.find_f32("TimeToGetToMaxForce").unwrap_or(0.0),
                    force_by_throttle: curve("TractiveEffortVThrottle"),
                    gear_proportion: curve("TractiveEffortVsGearProportion"),
                    units: system
                        .objects("PowerUnit")
                        .map(|unit| GearedUnit {
                            idle_rpm: unit.find_f32("IdleRpm").unwrap_or(0.0),
                            max_rpm: unit.find_f32("MaxRpm").unwrap_or(0.0),
                            rpm_change_per_second: unit
                                .find_f32("MaxRpmChangePerSecond")
                                .unwrap_or(0.0),
                            automatic: unit
                                .find("GearBox")
                                .is_some_and(|gearbox| gearbox.flag("Automatic")),
                            gears: unit
                                .find("GearBox")
                                .map(|gearbox| {
                                    gearbox
                                        .objects("Gear")
                                        .map(|gear| {
                                            (
                                                gear.find_f32("MaxSpeed").unwrap_or(0.0),
                                                gear.find_f32("MaximumTractiveEffort")
                                                    .unwrap_or(0.0),
                                            )
                                        })
                                        .collect()
                                })
                                .unwrap_or_default(),
                        })
                        .collect(),
                }
            } else if system.class() == "EngineSimulation::cDieselElectricSubSystemBlueprint" {
                let units: f32 = system
                    .objects("PowerUnit")
                    .filter_map(|unit| unit.find_f32("MaxPowerAtRail"))
                    .sum();
                let curve = |field: &'static str| {
                    system
                        .find(field)
                        .and_then(|container| container.find_text("CsvFile"))
                        .unwrap_or_default()
                        .to_owned()
                };
                Traction::Diesel {
                    max_force: system.f32("MaxForce")?,
                    max_speed: system.f32("MaxSpeed")?,
                    power: if units > 0.0 {
                        units
                    } else {
                        system.find_f32("MaxPower").unwrap_or(0.0)
                    },
                    has_thyristor_control: system.flag("HasThyristorControl"),
                    time_to_max_force: system.find_f32("TimeToGetToMaxForce").unwrap_or(0.0),
                    force_by_speed: curve("TractiveForceVSpeed"),
                    force_by_throttle: curve("TractiveEffortVThrottle"),
                }
            } else {
                Traction::Other(system.class().to_owned())
            };
            let brakes = read_brakes(system);
            let brake_percent = system
                .find("TrainBrakeAssembly")
                .and_then(|brake| brake.find("BrakeType"))
                .and_then(|kind| kind.find_f32("MaxForcePercentOfVehicleWeight"))
                .or_else(|| {
                    brakes
                        .air
                        .as_ref()
                        .or(brakes.vacuum.as_ref())
                        .map(|brake| brake.max_force_percent)
                });
            Ok(Self {
                traction,
                brake_percent,
                brakes,
                // The game keeps one dynamic brake: the last of the list.
                dynamic_brake: system.objects("DynamicBrakesSystem").last().map(|dynamic| {
                    DynamicBrakeBlueprint {
                        delay: dynamic.find_f32("DelayBeforeEngaging").unwrap_or(0.0),
                        max_force: dynamic.find_f32("MaxForce").unwrap_or(0.0),
                        effort_by_speed: dynamic
                            .find("BrakeEffortVsSpeed")
                            .and_then(|curve| curve.find_text("CsvFile"))
                            .unwrap_or_default()
                            .to_owned(),
                    }
                }),
                power_cut_pressure: system
                    .find_f32("CylinderPressureForBrakeToCutPower")
                    .unwrap_or(0.0),
                anti_slip_pressure: system
                    .find_f32("AntiSlipBrakeCylinderPressure")
                    .unwrap_or(0.0),
                fuel: read_fuel_use(system),
                max_current: system.find_f32("MaxCurrent").unwrap_or_default(),
                max_power: system.find_f32("MaxPower").unwrap_or_default(),
                current_limit: match system.flag("HasThyristorControl") {
                    true => String::new(),
                    false => system
                        .find("TractiveEffortVThrottle")
                        .and_then(|container| container.find_text("CsvFile"))
                        .unwrap_or_default()
                        .to_owned(),
                },
                power_units: system.objects("PowerUnit").map(read_power_unit).collect(),
                air_system: system
                    .find("AirSystem")
                    .and_then(|air| {
                        air.find("EngineSimulation::cBrakeAirSystemBlueprint")
                            .or(Some(air))
                    })
                    .and_then(read_air_system),
                script: read_script(simulation),
            })
        })
    }
}

fn read_power_unit(unit: View) -> PowerUnit {
    let number = |field| unit.find_f32(field).unwrap_or_default();
    PowerUnit {
        idle_rpm: number("IdleRpm"),
        max_rpm: number("MaxRpm"),
        rpm_rate: number("MaxRpmChangePerSecond"),
        activation_speed: number("ActivationSpeed"),
    }
}

fn read_fuel_use(system: View) -> FuelUse {
    let number = |field| system.find_f32(field).unwrap_or_default();
    let unit = system.objects("PowerUnit").next();
    let rpm = |field| unit.and_then(|unit| unit.find_f32(field));
    FuelUse {
        most: number("DieselUsedPerHourAtMaxPower"),
        least: number("DieselUsedPerHourAtIdle"),
        rpm: ["IdleRpm", "MaxRpm"].map(|field| rpm(field).unwrap_or_default()),
    }
}

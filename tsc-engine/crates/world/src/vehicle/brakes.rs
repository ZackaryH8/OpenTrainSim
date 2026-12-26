//! Reading the brake equipment of a blueprint: the control, distributor, air and vacuum parts.

use super::*;

/// The brake assemblies held by `owner`: a sub-system, or a vehicle's rail component.
pub(super) fn read_brakes(owner: View<'_>) -> BrakeBlueprints {
    let assembly = |name: &'static str| owner.find(name);
    let data = |brake: View<'_>| brake.find("BrakeType").and_then(read_air_brake);
    let mut brakes = BrakeBlueprints {
        loco: assembly("LocoBrakeAssembly").and_then(data),
        ..BrakeBlueprints::default()
    };
    let Some(train) = assembly("TrainBrakeAssembly") else {
        return brakes;
    };
    if let (Some(air), Some(vacuum)) = (train.find("AirBrake"), train.find("VacuumBrake")) {
        brakes.air = read_air_brake(air);
        brakes.vacuum = read_air_brake(vacuum);
        // Both halves of a dual brake take the air half's force (IDA 0x180be97f0).
        if let (Some(air), Some(vacuum)) = (&brakes.air, &mut brakes.vacuum) {
            vacuum.max_force_percent = air.max_force_percent;
        }
    } else if let Some(brake) = data(train) {
        if brake.is_vacuum {
            brakes.vacuum = Some(brake);
        } else {
            brakes.air = Some(brake);
        }
    }
    brakes
}

pub(super) fn equipment_type(name: &str) -> u32 {
    match name {
        "eSteam" => 1,
        "eAirSinglePipe" => 2,
        "eAirTwinPipe" => 3,
        "eVacuumSinglePipe" => 4,
        "eVacuumTwinPipe" => 5,
        "eElectroPneumatic" => 6,
        "eElectronicallyControlledPneumatic" => 7,
        "eAirPiped" => 8,
        "eVacuumPiped" => 9,
        _ => 0,
    }
}

pub(super) fn read_air_brake(data: View<'_>) -> Option<AirBrakeBlueprint> {
    // Only the air brake has these fields.
    let max_system_pressure = data.find_f32("MaxSystemPressure")?;
    let control = data.find("Control").and_then(|control| {
        Some(BrakeControlBlueprint {
            cab_control: control.find_text("CabControlName")?.to_owned(),
            max_quick_release_rate: control.find_f32("MaxQuickReleaseRate").unwrap_or(0.0),
            emergency_application_rate: control.find_f32("EmergencyApplicationRate").unwrap_or(0.0),
            minimum_reduction_pressure: control.find_f32("MinimumReductionPressure").unwrap_or(0.0),
            full_service_pressure_drop: control.find_f32("FullServicePressureDrop").unwrap_or(0.0),
            max_pressure_drop_in_normal_application: control
                .find_f32("MaxPressureDropInNormalApplication")
                .unwrap_or(0.0),
            min_continuous_service_release_rate: control
                .find_f32("MinContinuousServiceReleaseRate")
                .unwrap_or(0.0),
        })
    });
    let distributor = data.find("Distributor").map(|d| DistributorBlueprint {
        normal_full_release_pressure: d.find_f32("NormalFullReleasePressure").unwrap_or(0.0),
        full_service_pressure: d.find_f32("FullServicePressure").unwrap_or(0.0),
        train_pipe_control_ratio: d.find_f32("TrainPipeControlRatio").unwrap_or(0.0),
        max_emergency_res_pressure: d.find_f32("MaxEmergencyResPressure").unwrap_or(0.0),
        max_aux_res_pressure: d.find_f32("MaxAuxResPressure").unwrap_or(0.0),
        emergency_application_pressure: d.find_f32("EmergencyApplicationPressure").unwrap_or(0.0),
    });
    let emergency = data.find("EmergencyBraking").map(|e| {
        (
            e.find_f32("ReservoirPressure").unwrap_or(0.0),
            e.find_f32("ChargeRate").unwrap_or(0.0),
        )
    });
    let auxiliary = data.find("AuxiliaryBraking").map(|a| {
        (
            a.find_f32("MaxChargingRate").unwrap_or(0.0),
            a.find_f32("MaxReservoirPressure").unwrap_or(0.0),
        )
    });
    Some(AirBrakeBlueprint {
        equipment_type: data.find_text("EquipmentType").map_or(0, equipment_type),
        // The game picks the brake by its class (IDA 0x180be97f0), not by `EquipmentType`.
        is_vacuum: data.class().contains("VacuumBrake"),
        max_force_percent: data
            .find_f32("MaxForcePercentOfVehicleWeight")
            .unwrap_or(0.0),
        control,
        hand_brake_force: data
            .find("Handbrake")
            .and_then(|hand| hand.find_f32("MaxForce"))
            .unwrap_or(0.0),
        graduated_release: data.flag("GraduatedRelease")
            || data.find_text("GraduatedRelease") == Some("eTrue"),
        proportional: data.flag("ProportionalBrake")
            || data.find_text("ProportionalBrake") == Some("eTrue"),
        max_release_rate: data.find_f32("MaxReleaseRate").unwrap_or(0.0),
        max_application_rate: data.find_f32("MaxApplicationRate").unwrap_or(0.0),
        max_cylinder_pressure: data.find_f32("MaxCylinderPressure").unwrap_or(0.0),
        pressure_for_max_force: data.find_f32("PressureForMaxForce").unwrap_or(0.0),
        max_system_pressure,
        min_system_pressure: data.find_f32("MinSystemPressure").unwrap_or(0.0),
        distributor,
        emergency,
        auxiliary,
        pressure_gained_from_one_pipe_pounds: data
            .find_f32("PressureGainedFromOnePipePounds")
            .unwrap_or(0.0),
        retainer_type: match data.find_text("RetainerType") {
            Some("e3PositionRetainer") => 1,
            Some("e4PositionRetainer") => 2,
            _ => 0,
        },
        triple_valve_ratio: data.find_f32("TripleValveRatio").unwrap_or(0.0),
        retainer_slow_release_rate: data.find_f32("RetainerSlowReleaseRate").unwrap_or(0.0),
    })
}

pub(super) fn read_air_system(air: View<'_>) -> Option<AirSystemBlueprint> {
    Some(AirSystemBlueprint {
        min_air_pressure: air.find_f32("MinAirPressure").unwrap_or(0.0),
        cut_out_pressure: air.find_f32("CutOutPressure")?,
        restart_pressure: air.find_f32("RestartPressure").unwrap_or(0.0),
        reservoir_volume: air.find_f32("ReservoirVolume").unwrap_or(0.0),
        main_res_max_air_pressure: air.find_f32("MainResMaxAirPressure").unwrap_or(0.0),
        compressor_power_rating: air
            .find("Compressor")
            .and_then(|compressor| compressor.find_f32("PowerRating"))
            .unwrap_or(0.0),
    })
}

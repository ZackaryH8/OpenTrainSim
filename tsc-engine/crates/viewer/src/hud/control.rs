//! The controls of the game's HUD layouts, which know each by a number (`HUDControlID`).

use controls::{ControlSet, Notch};

use super::Lever;

pub const REVERSER: u32 = 100;
#[cfg(test)]
pub const REGULATOR: u32 = 101;
pub const COMBINED: u32 = 102;
pub const GEAR_LEVER: u32 = 103;
pub const TRAIN_BRAKE: u32 = 104;
pub const ENGINE_BRAKE: u32 = 105;
pub const DYNAMIC_BRAKE: u32 = 106;
pub const EMERGENCY_BRAKE: u32 = 107;
pub const HORN: u32 = 111;
pub const BELL: u32 = 112;
pub const WIPERS: u32 = 113;
pub const SANDER: u32 = 114;
pub const LIGHTS: u32 = 115;
pub const PANTOGRAPH: u32 = 116;
pub const START: u32 = 133;
pub const AMMETER: u32 = 135;
pub const PIPE: u32 = 143;
#[cfg(test)]
pub const VACUUM_PIPE: u32 = 144;
pub const AIR_PIPE: u32 = 145;
pub const TRAIN_CYLINDER: u32 = 146;
pub const LOCO_CYLINDER: u32 = 147;
pub const VACUUM_CHAMBER: u32 = 149;
pub const RPM: u32 = 154;
pub const AWS_RESET: u32 = 156;
pub const AWS_COUNT: u32 = 157;

/// The names of the controls from [`REVERSER`] on.
const NAMES: [&str; 60] = [
    "Reverser",
    "Regulator",
    "ThrottleAndBrake",
    "GearLever",
    "TrainBrakeControl",
    "EngineBrakeControl",
    "DynamicBrake",
    "EmergencyBrake",
    "HandBrake",
    "WarningSystemReset",
    "StartShutdown",
    "Horn",
    "Bell",
    "Wipers",
    "Sander",
    "Headlights",
    "PantographControl",
    "FrontPantographControl",
    "RearPantographControl",
    "DoorsOpenCloseLeft",
    "DoorsOpenCloseRight",
    "FireboxDoor",
    "ExhaustInjectorSteamOnOff",
    "ExhaustInjectorWater",
    "LiveInjectorSteamOnOff",
    "LiveInjectorWater",
    "Damper",
    "Blower",
    "Stoking",
    "CylinderCock",
    "SteamHeating",
    "WaterScoopRaiseLower",
    "SmallCompressorOnOff",
    "Startup",
    "Speedometer",
    "Ammeter",
    "RpmDial",
    "Accelerometer",
    "SteamChestPressureGauge",
    "BoilerPressureGauge",
    "SteamHeatingPressureGauge",
    "WaterGauge",
    "SafetyValve",
    "BrakePipePressure",
    "VacuumBrakePipePressure",
    "AirBrakePipePressure",
    "TrainBrakeCylinderPressure",
    "LocoBrakeCylinderPressure",
    "MainReservoirPressure",
    "VacuumBrakeChamberPressure",
    "EqReservoirPressure",
    "BrakeBailOff",
    "Current",
    "TractiveEffort",
    "RPM",
    "CompressorState",
    "AWSReset",
    "AWSWarnCount",
    "SimpleThrottle",
    "SimpleChangeDirection",
];

/// A control of the vehicle as the HUD has it.
#[derive(Debug, Clone, PartialEq)]
pub struct Dial {
    pub lever: Lever,
    /// The notch it is in, if its blueprint shows their names.
    pub notch: Option<Notch>,
    /// A tutorial points it out.
    pub pointed_out: bool,
}

/// The vehicle's own lever `name`, which goes before the control the physics reads, or that one
/// (`ResolveVirtualControlName`).
fn virtual_of(controls: &ControlSet, name: &str) -> Option<String> {
    let own = match name {
        "Regulator" => vec!["VirtualThrottle".to_owned()],
        "Reverser" => vec!["UserVirtualReverser".to_owned()],
        "TrainBrakeControl" => vec!["VirtualBrake".to_owned(), "M8Brake".to_owned()],
        _ => vec![format!("Virtual{name}")],
    };
    own.into_iter()
        .chain([name.to_owned()])
        .find(|name| controls.exists(name))
}

/// A gauge by its name, in whichever unit the vehicle has it (`HUD_FindControlNameWithUnit`).
fn gauge_of(controls: &ControlSet, name: &str) -> Option<String> {
    let with = |unit| format!("{name}{unit}");
    ["PSI", "BAR", "INCHES"]
        .map(with)
        .into_iter()
        .find(|name| controls.exists(name))
}

/// Which of the vehicle's controls each number stands for; those it does not have are left out.
/// With `vacuum` its brake is a vacuum brake.
pub fn of_vehicle(controls: &ControlSet, vacuum: bool) -> Vec<(u32, String)> {
    let any = |name: &str| virtual_of(controls, name).or_else(|| gauge_of(controls, name));
    let [pipe, cylinder] = if vacuum {
        ["VacuumBrakePipePressure", "VacuumBrakeChamberPressure"]
    } else {
        ["AirBrakePipePressure", "TrainBrakeCylinderPressure"]
    };
    (REVERSER..)
        .zip(NAMES)
        .filter_map(|(id, name)| {
            let found = any(name).or_else(|| match id {
                PIPE..=AIR_PIPE => any(pipe).or_else(|| any("BrakePipePressure")),
                TRAIN_CYLINDER | LOCO_CYLINDER | VACUUM_CHAMBER => {
                    any(cylinder).or_else(|| any("LocoBrakeCylinderPressure"))
                }
                _ => None,
            })?;
            Some((id, found))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use controls::Setting;

    use super::*;

    fn names(names: &[&str], vacuum: bool) -> Vec<(u32, String)> {
        let setting = |name: &&str| Setting::new(name, 0.0, 1.0, 0.0);
        of_vehicle(
            &ControlSet::new(names.iter().map(setting).collect()),
            vacuum,
        )
    }

    fn of(all: &[(u32, String)], id: u32) -> Option<&str> {
        let found = all.iter().find(|(own, _)| *own == id);
        found.map(|(_, name)| name.as_str())
    }

    #[test]
    fn a_scripted_vehicles_own_levers_go_first() {
        let all = names(
            &[
                "Regulator",
                "VirtualThrottle",
                "TrainBrakeControl",
                "M8Brake",
                "Reverser",
                // The game does not take this one for the reverser.
                "VirtualReverser",
                "Horn",
                "VirtualHorn",
            ],
            false,
        );
        assert_eq!(of(&all, REGULATOR), Some("VirtualThrottle"));
        assert_eq!(of(&all, TRAIN_BRAKE), Some("M8Brake"));
        assert_eq!(of(&all, REVERSER), Some("Reverser"));
        assert_eq!(of(&all, HORN), Some("VirtualHorn"));
        assert_eq!(of(&all, BELL), None);
    }

    #[test]
    fn gauges_are_found_in_their_unit() {
        let all = names(&["AirBrakePipePressurePSI", "RPM"], false);
        for id in [PIPE, VACUUM_PIPE, AIR_PIPE] {
            assert_eq!(of(&all, id), Some("AirBrakePipePressurePSI"));
        }
        assert_eq!(of(&all, RPM), Some("RPM"));
        let all = names(&["VacuumBrakeChamberPressureINCHES"], true);
        assert_eq!(
            of(&all, TRAIN_CYLINDER),
            Some("VacuumBrakeChamberPressureINCHES")
        );
    }

    #[test]
    fn the_numbers_fit_the_names() {
        for (id, name) in [
            (START, "Startup"),
            (AMMETER, "Ammeter"),
            (RPM, "RPM"),
            (VACUUM_CHAMBER, "VacuumBrakeChamberPressure"),
            (AWS_RESET, "AWSReset"),
            (PANTOGRAPH, "PantographControl"),
        ] {
            assert_eq!(NAMES[(id - REVERSER) as usize], name);
        }
    }
}

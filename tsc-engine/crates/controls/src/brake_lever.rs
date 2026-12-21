//! What the engine reads from a brake lever: the handle state and the lever fraction.
//!
//! Spec: `tsc-spec/specs/brakes.md`, "The lever layer" (`cEngineSimBrakeControl`, IDA 0x180bfa210
//! and 0x180bf9670). The state is the identifier of the notch the control is in; the fraction is
//! how far through the notch it is, turned round for the release and throttle states.

use crate::Setting;

/// The identifiers the brake control knows, in the order of its state numbers.
pub const BRAKE_STATES: [&str; 23] = [
    "Direct",
    "MaxQuickRelease",
    "HoldLapped",
    "Hold",
    "SelfLapped",
    "NeutralHandleOff",
    "MinimalReduction",
    "FullService",
    "Suppression",
    "Emergency",
    "GraduatedQuickRelease",
    "Release",
    "ReleaseLapped",
    "EPApply",
    "EPHold",
    "Running",
    "GraduatedSelfLap",
    "Apply",
    "ContinuousService",
    "GraduatedSelfLapLimited",
    "GraduatedSelfLapLimitedHolding",
    "GraduatedSelfLapLimitedKeepPressure",
    "Throttle",
];

/// The state number of `Emergency`.
pub const EMERGENCY: usize = 9;

/// The handle state and lever fraction (`cEngineSimBrakeControl` +0x10 and +0x0C).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BrakeLever {
    pub state: usize,
    pub fraction: f32,
}

/// A state number from a notch identifier; `None` if the control does not know it.
pub fn brake_state(identifier: &str) -> Option<usize> {
    BRAKE_STATES.iter().position(|name| *name == identifier)
}

/// Reads a brake control at `value`. The fraction is turned round for `Release`, `ReleaseLapped`
/// and `Throttle` only.
/// A control with no named notches, or with a notch the
/// brake does not know, is state 0 (`Direct`): then the fraction is the position in the notch,
/// 0 when there are no notches at all.
pub fn read_brake_lever(setting: &Setting, value: f32) -> BrakeLever {
    let (identifier, position) = setting.current_notch(value).unwrap_or(("", 0.0));
    let state = brake_state(identifier).unwrap_or(0);
    match state {
        1..=9 => BrakeLever {
            state,
            fraction: 0.0,
        },
        11 | 12 | 22 => BrakeLever {
            state,
            fraction: 1.0 - position,
        },
        10..=21 => BrakeLever {
            state,
            fraction: position,
        },
        _ => BrakeLever {
            state: 0,
            fraction: position,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The Class 166's `TrainBrakeControl`: `Release` 0, `Direct` 0.1, `Emergency` 1.
    fn class_166() -> Setting {
        let mut setting = Setting::new("TrainBrakeControl", 0.0, 1.0, 0.0);
        setting.identifiers = vec![
            ("Release".to_owned(), 0.0),
            ("Direct".to_owned(), 0.1),
            ("Emergency".to_owned(), 1.0),
        ];
        setting
    }

    #[test]
    fn the_state_table_matches_the_game() {
        assert_eq!(brake_state("Direct"), Some(0));
        assert_eq!(brake_state("Emergency"), Some(EMERGENCY));
        assert_eq!(brake_state("Release"), Some(11));
        assert_eq!(brake_state("Throttle"), Some(22));
        assert_eq!(brake_state("Dummy1"), None);
    }

    #[test]
    fn the_script_steps_of_the_class_166_land_in_direct() {
        let lever = class_166();
        // The script sets 0.44; the Direct notch runs 0.1 to 1, so the position is 0.34 / 0.9.
        let read = read_brake_lever(&lever, 0.44);
        assert_eq!(read.state, 0);
        assert!((read.fraction - 0.34 / 0.9).abs() < 1e-6);
    }

    #[test]
    fn release_is_a_graduated_state_and_flips_the_position() {
        let lever = class_166();
        let read = read_brake_lever(&lever, 0.05);
        assert_eq!(read.state, 11);
        assert!((read.fraction - 0.5).abs() < 1e-6);
    }

    #[test]
    fn graduated_self_lap_is_not_turned_round() {
        // The Class 156: a touch past `Release` must be a touch of brake.
        let mut lever = Setting::new("TrainBrakeControl", 0.0, 1.0, 0.0);
        lever.identifiers = vec![
            ("Release".to_owned(), 0.0),
            ("GraduatedSelfLap".to_owned(), 0.01),
            ("FullService".to_owned(), 0.99),
        ];
        let read = read_brake_lever(&lever, 0.059);
        assert_eq!(read.state, 16);
        assert!((read.fraction - 0.05).abs() < 1e-6);
    }

    #[test]
    fn a_fixed_notch_state_has_no_fraction() {
        let mut lever = Setting::new("TrainBrakeControl", 0.0, 1.0, 0.0);
        lever.identifiers = vec![("Release".to_owned(), 0.0), ("FullService".to_owned(), 0.5)];
        assert_eq!(
            read_brake_lever(&lever, 0.7),
            BrakeLever {
                state: 7,
                fraction: 0.0
            }
        );
    }

    #[test]
    fn a_control_without_named_notches_reads_as_direct_with_nothing() {
        let lever = Setting::new("TrainBrakeControl", 0.0, 1.0, 0.0);
        assert_eq!(
            read_brake_lever(&lever, 0.8),
            BrakeLever {
                state: 0,
                fraction: 0.0
            }
        );
    }
}

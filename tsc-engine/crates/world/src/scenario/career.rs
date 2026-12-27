//! How a career scenario is scored: the numbers of its `CareerRules`.
//!
//! Spec: `scenarios.md`, "Career score".

use crate::view::View;

/// The rules of a career scenario. What a file leaves out has the game's default.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CareerRules {
    /// The score at the start.
    pub start_score: i32,
    /// How often speeding costs points, seconds.
    pub speed_check_seconds: f32,
    /// Seconds of speeding after which its cost starts to multiply.
    pub speed_multiplier_seconds: f32,
    pub speed_multiplier: f32,
    /// How often rough riding costs points, seconds.
    pub comfort_check_seconds: f32,
    pub points_per_g: f32,
    /// The most force along the train that is comfortable, g.
    pub comfort_limit_g: f32,
    /// The same for sideways force.
    pub lateral_comfort_limit_g: f32,
    pub late_points_per_second: f32,
    /// (The misspelling in the file is the game's.)
    pub late_multiplier_per_minute: f32,
    pub missed_stop_points: f32,
    pub leave_early_points: f32,
    /// For arriving on time.
    pub arrival_points: f32,
    /// Per second.
    pub wheel_slip_points: f32,
    /// For using the emergency brake.
    pub error_points: f32,
    /// Fuel units that cost nothing.
    pub fuel_threshold: f32,
    /// For each unit above that.
    pub fuel_points: f32,
    /// Per second.
    pub emergency_braking_points: f32,
    /// For stopping exactly on a stopping point.
    pub accuracy_bonus: f32,
    /// Off the bonus for each metre away.
    pub accuracy_penalty: f32,
    /// The most that can come off it.
    pub max_accuracy_penalty: f32,
    /// For each carriage that was not at the platform.
    pub carriages_penalty: f32,
    /// Up to 4, a loaded carriage gains 10 points instead.
    pub code_version: i32,
    /// The score a gold medal takes.
    pub gold: i32,
    pub silver: i32,
    pub bronze: i32,
    /// For passing a whistle board without sounding the horn.
    pub whistle_sign_points: f32,
}

impl Default for CareerRules {
    fn default() -> Self {
        Self {
            start_score: 0,
            speed_check_seconds: 1.0,
            speed_multiplier_seconds: 5.0,
            speed_multiplier: 2.0,
            comfort_check_seconds: 1.0,
            points_per_g: 100.0,
            comfort_limit_g: 0.08,
            lateral_comfort_limit_g: 0.2,
            late_points_per_second: 1.0,
            late_multiplier_per_minute: 2.0,
            missed_stop_points: 200.0,
            leave_early_points: 200.0,
            arrival_points: 200.0,
            wheel_slip_points: 5.0,
            error_points: 50.0,
            fuel_threshold: 500.0,
            fuel_points: 1.0,
            emergency_braking_points: 1.0,
            accuracy_bonus: 200.0,
            accuracy_penalty: 1.0,
            max_accuracy_penalty: 500.0,
            carriages_penalty: 0.0,
            code_version: 5,
            gold: 900,
            silver: 750,
            bronze: 500,
            whistle_sign_points: 0.0,
        }
    }
}

impl CareerRules {
    /// Reads the `CareerRules` of the scenario's properties.
    pub(super) fn read(rules: View) -> Self {
        let mut read = Self::default();
        let number = |field, into: &mut f32| {
            *into = rules.find_f32(field).unwrap_or(*into);
        };
        number("SpeedCheckIntervalSec", &mut read.speed_check_seconds);
        number(
            "SpeedMultiplierThresholdSec",
            &mut read.speed_multiplier_seconds,
        );
        number("SpeedMultiplier", &mut read.speed_multiplier);
        number("ComfortCheckIntervalSec", &mut read.comfort_check_seconds);
        number("PointsPerGPerInterval", &mut read.points_per_g);
        number("ComfortForceLimitG", &mut read.comfort_limit_g);
        number(
            "LateralComfortForceLimitG",
            &mut read.lateral_comfort_limit_g,
        );
        number("LatePointsPerSecond", &mut read.late_points_per_second);
        number(
            "LateMuliplierPerMinute",
            &mut read.late_multiplier_per_minute,
        );
        number("MissedStopPoints", &mut read.missed_stop_points);
        number("LeaveEarlyPoints", &mut read.leave_early_points);
        number("ArrivalPoints", &mut read.arrival_points);
        number("WheelslipPointsPerSec", &mut read.wheel_slip_points);
        number("PointsPerOpError", &mut read.error_points);
        number("FuelUsageThreshold", &mut read.fuel_threshold);
        number("FuelPointsPerUnitUsed", &mut read.fuel_points);
        number(
            "EmergencyBrakingPointsPerSec",
            &mut read.emergency_braking_points,
        );
        number("AccuracyBonus", &mut read.accuracy_bonus);
        number("AccuracyPenalty", &mut read.accuracy_penalty);
        number("MaxAccuracyPenalty", &mut read.max_accuracy_penalty);
        number("CarriagesPenalty", &mut read.carriages_penalty);
        number("WhistleSignPoints", &mut read.whistle_sign_points);
        let whole = |field, into: &mut i32| {
            *into = rules.find_i32(field).unwrap_or(*into);
        };
        whole("StartScore", &mut read.start_score);
        whole("CodeVersion", &mut read.code_version);
        whole("GoldMedalThreshold", &mut read.gold);
        whole("SilverMedalThreshold", &mut read.silver);
        whole("BronzeMedalThreshold", &mut read.bronze);
        read
    }
}

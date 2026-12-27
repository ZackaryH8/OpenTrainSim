//! The driver's brake valve: handle state and lever fraction in, brake pipe pressure out.
//!
//! Spec: `tsc-spec/specs/brakes.md`, "Handle valve" (`cEngineSimBrakeControl`, IDA 0x180bf86d0).
//! Pressures are in psi, rates in psi per second, on a vacuum brake too.

use controls::BrakeLever;
use saves::Archive;

/// What the valve takes from the vehicle's brake blueprint.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BrakeRates {
    /// `MaxReleaseRate`: how fast the pipe pressure may rise.
    pub release: f32,
    /// `MaxApplicationRate`: how fast it may fall.
    pub application: f32,
    /// `MinSystemPressure`.
    pub min_system_pressure: f32,
}

/// The brake control blueprint (`cBrakeControlBlueprint`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ControlData {
    pub max_quick_release_rate: f32,
    pub emergency_application_rate: f32,
    pub minimum_reduction: f32,
    pub full_service_drop: f32,
    /// `MaxPressureDropInNormalApplication`: the game fills it in on the first `Apply` if it is 0.
    pub max_drop_normal: f32,
    pub min_continuous_release_rate: f32,
}

/// The state of one brake valve.
#[derive(Debug, Clone, PartialEq)]
pub struct HandleValve {
    /// `BrakePipePressure`.
    pub pressure: f32,
    /// The pressure held when the handle was lapped (`LappedTrainPipePressure`).
    pub lapped: f32,
    /// The second lap pressure of the limited self-lap states.
    pub lapped_limited: f32,
    /// `MaxUsablePressure`.
    pub max_usable: f32,
    /// The pressure after the last step.
    pub last: f32,
    pub control: ControlData,
}

impl HandleValve {
    pub(crate) fn keep(&mut self, archive: &mut Archive) {
        archive.value("pressure", &mut self.pressure);
        archive.value("lapped", &mut self.lapped);
        archive.value("lapped-limited", &mut self.lapped_limited);
        archive.value("max-usable", &mut self.max_usable);
        archive.value("last", &mut self.last);
        archive.value("max-drop", &mut self.control.max_drop_normal);
    }

    /// A valve charged to `max_usable`.
    pub fn new(max_usable: f32, control: ControlData) -> Self {
        Self {
            pressure: max_usable,
            lapped: max_usable,
            lapped_limited: max_usable,
            max_usable,
            last: max_usable,
            control,
        }
    }

    /// Moves the pressure towards `target` by at most the release rate up or the application
    /// rate down, over `dt` seconds.
    fn toward(&mut self, target: f32, dt: f32, rates: &BrakeRates) {
        let delta = target - self.pressure;
        if delta > 0.0 {
            self.pressure += delta.min(rates.release * dt);
        } else if delta < 0.0 {
            self.pressure -= (-delta).min(rates.application * dt);
        }
    }

    /// Never rises above `limit`, never under the system minimum.
    fn clamp(&mut self, rates: &BrakeRates) {
        if rates.min_system_pressure > self.pressure {
            self.pressure = rates.min_system_pressure;
        } else if self.pressure > self.max_usable {
            self.pressure = self.max_usable;
        }
    }

    /// One step of `dt` seconds with the handle at `lever`; `limit` is the pressure the supply
    /// can give. Returns the new pipe pressure.
    pub fn step(&mut self, dt: f32, limit: f32, lever: BrakeLever, rates: &BrakeRates) -> f32 {
        let state = lever.state;
        let f = lever.fraction;
        let m = self.max_usable;
        let c = self.control;
        if !matches!(state, 2 | 4 | 8 | 18 | 19 | 20) {
            self.lapped = self.pressure;
        }
        match state {
            0 => self.toward((1.0 - f) * m.min(limit), dt, rates),
            1 => self.rise(
                limit,
                (c.max_quick_release_rate * dt).min(m - self.pressure),
            ),
            4 => self.toward(self.lapped, dt, rates),
            6 => {
                self.toward(m - c.minimum_reduction, dt, rates);
                self.pressure = self.pressure.max(0.0);
            }
            7 => self.toward(m - c.full_service_drop, dt, rates),
            8 => {
                let target = (self.lapped - c.full_service_drop).min(m - c.minimum_reduction);
                let delta = target - self.pressure;
                if delta < 0.0 {
                    let cap = self.pressure.min(rates.application * dt);
                    self.pressure -= cap.min(-delta);
                }
                self.pressure = self.pressure.max(rates.min_system_pressure);
            }
            9 => {
                self.pressure -= self.pressure.min(dt * c.emergency_application_rate);
            }
            10 => {
                let f = 1.0 - f;
                self.rise(
                    limit,
                    (c.max_quick_release_rate * dt * f).min(m - self.pressure),
                );
            }
            11 | 12 | 22 => {
                let step = (rates.release * dt * f).min(m - self.pressure);
                if limit > self.pressure {
                    self.pressure += step.min(limit - self.pressure);
                }
            }
            13 => self.toward(m, dt, rates),
            15 => {
                let step = rates.release * dt * f * 0.66;
                self.rise(limit, step.min(m - self.pressure));
            }
            16 => {
                let floor = rates.min_system_pressure;
                let span = (m - floor).min(limit - floor);
                let target = (m - c.minimum_reduction).min(m - span * f);
                self.toward(target, dt, rates);
            }
            17 => {
                let step = self.pressure.min(rates.application * f * dt);
                self.pressure -= step.min(self.pressure);
                if self.control.max_drop_normal == 0.0 {
                    let range = m - rates.min_system_pressure;
                    if range.abs() > 0.0 {
                        self.control.max_drop_normal = range;
                    }
                }
            }
            18 => {
                let step = (dt * f * rates.application + c.min_continuous_release_rate)
                    .min(self.pressure - (self.lapped - c.full_service_drop));
                self.pressure -= step;
                self.pressure = self.pressure.max(rates.min_system_pressure);
            }
            19 => {
                let target = self.lapped
                    - ((c.full_service_drop - c.minimum_reduction) * f + (m - c.full_service_drop)
                        - c.minimum_reduction);
                if target > self.lapped_limited {
                    let step = (rates.release * dt)
                        .min(m - self.pressure)
                        .min(limit - self.pressure);
                    self.lapped_limited = self.lapped - c.full_service_drop;
                    self.pressure += step;
                } else {
                    self.fall_to(target, dt, rates);
                }
                self.clamp(rates);
            }
            20 | 21 => {
                let target = self.lapped
                    - ((c.full_service_drop - c.minimum_reduction) * f + c.minimum_reduction);
                self.fall_to(target, dt, rates);
                self.clamp(rates);
            }
            // 2, 3 and 12 hold, 5 is neutral, 14 does nothing; states the table does not know too.
            _ => {}
        }
        if !matches!(state, 19 | 20) {
            self.lapped_limited = self.pressure;
        }
        self.last = self.pressure;
        self.pressure
    }

    /// Rises by `step` if the supply (`limit`) is above the pipe, but never past `limit`.
    fn rise(&mut self, limit: f32, step: f32) {
        if limit > self.pressure {
            self.pressure += step.min(limit - self.pressure);
        }
    }

    /// Falls towards `target` (only when it is below), by at most the application rate.
    fn fall_to(&mut self, target: f32, dt: f32, rates: &BrakeRates) {
        let delta = target - self.pressure;
        if delta < 0.0 {
            let step = self.pressure.min(rates.application * dt).min(-delta);
            self.lapped_limited = self.pressure;
            self.pressure -= step;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 0.1;

    fn rates() -> BrakeRates {
        BrakeRates {
            release: 0.5,
            application: 1.0,
            min_system_pressure: 0.0,
        }
    }

    fn valve() -> HandleValve {
        HandleValve::new(
            5.0,
            ControlData {
                max_quick_release_rate: 2.0,
                emergency_application_rate: 4.0,
                minimum_reduction: 0.4,
                full_service_drop: 1.5,
                max_drop_normal: 0.0,
                min_continuous_release_rate: 0.01,
            },
        )
    }

    fn at(state: usize, fraction: f32) -> BrakeLever {
        BrakeLever { state, fraction }
    }

    #[test]
    fn direct_applies_at_the_application_rate_and_releases_at_the_release_rate() {
        let mut v = valve();
        v.step(DT, 5.0, at(0, 1.0), &rates());
        assert!((v.pressure - 4.9).abs() < 1e-6);
        v.step(DT, 5.0, at(0, 0.0), &rates());
        assert!((v.pressure - 4.95).abs() < 1e-6);
    }

    #[test]
    fn direct_target_is_capped_by_the_supply_limit() {
        let mut v = valve();
        v.pressure = 3.0;
        v.step(10.0, 2.0, at(0, 0.0), &rates());
        assert_eq!(v.pressure, 2.0);
    }

    #[test]
    fn hold_laps_where_it_was_and_self_lapped_goes_back_to_it() {
        let mut v = valve();
        v.pressure = 4.0;
        v.step(DT, 5.0, at(3, 0.0), &rates());
        v.pressure = 3.0;
        v.step(DT, 5.0, at(4, 0.0), &rates());
        assert!((v.pressure - 3.05).abs() < 1e-6);
        assert_eq!(v.lapped, 4.0);
    }

    #[test]
    fn full_service_stops_at_the_drop() {
        let mut v = valve();
        for _ in 0..100 {
            v.step(DT, 5.0, at(7, 0.0), &rates());
        }
        assert!((v.pressure - 3.5).abs() < 1e-5);
    }

    #[test]
    fn emergency_empties_the_pipe() {
        let mut v = valve();
        for _ in 0..20 {
            v.step(DT, 5.0, at(9, 0.0), &rates());
        }
        assert_eq!(v.pressure, 0.0);
    }

    #[test]
    fn release_rises_with_the_lever_fraction_and_the_limit() {
        let mut v = valve();
        v.pressure = 3.0;
        v.step(DT, 5.0, at(11, 0.5), &rates());
        assert!((v.pressure - 3.025).abs() < 1e-6);
        v.step(DT, 3.03, at(11, 1.0), &rates());
        assert!((v.pressure - 3.03).abs() < 1e-6);
        v.step(DT, 3.01, at(11, 1.0), &rates());
        assert!((v.pressure - 3.03).abs() < 1e-6);
    }

    #[test]
    fn quick_release_is_faster_than_release() {
        let mut v = valve();
        v.pressure = 3.0;
        v.step(DT, 5.0, at(1, 0.0), &rates());
        assert!((v.pressure - 3.2).abs() < 1e-6);
    }

    #[test]
    fn apply_falls_with_the_lever_and_sets_the_normal_drop_once() {
        let mut v = valve();
        v.step(DT, 5.0, at(17, 0.5), &rates());
        assert!((v.pressure - 4.95).abs() < 1e-6);
        assert_eq!(v.control.max_drop_normal, 5.0);
    }

    #[test]
    fn suppression_never_rises_and_keeps_the_system_minimum() {
        let mut v = valve();
        v.pressure = 1.0;
        v.lapped = 0.7;
        let mut r = rates();
        r.min_system_pressure = 0.5;
        for _ in 0..100 {
            v.step(DT, 5.0, at(8, 0.0), &r);
        }
        assert!((v.pressure - 0.5).abs() < 1e-6);
        v.pressure = 0.2;
        v.step(DT, 5.0, at(8, 0.0), &r);
        assert_eq!(v.pressure, 0.5);
    }

    #[test]
    fn continuous_service_bleeds_down_to_the_system_minimum() {
        let mut v = valve();
        v.lapped = 5.0;
        v.step(DT, 5.0, at(18, 1.0), &rates());
        // min(0.1 + 0.01, 5 - 3.5) = 0.11
        assert!((v.pressure - 4.89).abs() < 1e-6);
    }

    #[test]
    fn limited_self_lap_applies_to_a_notch_and_holds() {
        let mut v = valve();
        v.lapped = 5.0;
        // t = 5 - ((1.5 - 0.4) * 1 + 0.4) = 3.5
        for _ in 0..100 {
            v.step(DT, 5.0, at(20, 1.0), &rates());
        }
        assert!((v.pressure - 3.5).abs() < 1e-5, "{}", v.pressure);
        assert!((v.lapped_limited - 3.5).abs() < 1e-5);
    }

    #[test]
    fn an_unknown_or_neutral_state_changes_nothing() {
        let mut v = valve();
        v.pressure = 3.3;
        for state in [2, 3, 5, 14, 40] {
            v.step(DT, 5.0, at(state, 1.0), &rates());
            assert_eq!(v.pressure, 3.3);
        }
    }
}

//! The speed and engine gauges the game writes into controls, which cab dials, sounds and scripts
//! read: the driven vehicle's, and those of engines the computer drives. Nothing simulates the
//! latter, so theirs are worked out from how the train moves (spec: `ai-traffic.md`, "What its
//! engines show").

use physics::{Car, Consist, Curve, Diesel, KILONEWTONS_PER_POUND_FORCE};
use world::PowerUnit;

use super::*;

/// What an engine's blueprint says about its gauges.
#[derive(Debug, Clone, Default)]
pub(super) struct Dials {
    /// Amperes at full force.
    pub max_current: f32,
    /// kN against percent throttle: what the current shown is held to. Empty for none.
    pub current_limit: Curve,
    pub units: Vec<PowerUnit>,
    /// `MaxPower`, horsepower.
    pub max_power: f32,
}

impl Dials {
    /// The current of an engine of `max_force` (thousands of pounds-force) giving `effort` of it at
    /// `throttle` (spec: `physics.md`, electric rule 6).
    fn current(&self, effort: f32, throttle: f32, max_force: f32) -> f32 {
        let mut part = effort.abs();
        let max = KILONEWTONS_PER_POUND_FORCE * 1000.0 * max_force;
        if !self.current_limit.is_empty() && max > 0.0 {
            part = part.min(self.current_limit.at(100.0 * throttle).abs() / max);
        }
        self.max_current * part
    }

    /// Moves the speed of each power unit on for `seconds`. With thyristor control an engine turns
    /// no faster than the power asked of it needs (spec: `physics.md`, diesel rule 2).
    fn turn(&self, rpm: &mut [f32], engine: &Diesel, speed: f32, throttle: f32, seconds: f32) {
        // ASSUMPTION(Q157): under 2 m/s it asks for as much as at 2 m/s.
        let asked =
            speed.max(2.0) * throttle * engine.max_force * 1000.0 * KILONEWTONS_PER_POUND_FORCE;
        let share = match engine.thyristor {
            true if self.max_power > 0.0 => (asked / (KILOWATTS_PER_HP * self.max_power)).min(1.0),
            _ => throttle,
        };
        for (rpm, unit) in rpm.iter_mut().zip(&self.units) {
            let away = unit.aim(share, speed) - *rpm;
            let rate = unit.rpm_rate.max(0.0);
            // At the full rate while far off, then closing in on it.
            *rpm += away.clamp(-rate, rate) * seconds.min(1.0);
        }
    }
}

const KILOWATTS_PER_HP: f32 = 0.7457;

/// How a train without the player moves, and what it is made of.
#[derive(Debug, Clone, Copy)]
struct Haul {
    /// Metres per second, whichever way it goes.
    speed: f32,
    /// Metres per second squared, positive as it gets faster.
    acceleration: f32,
    vehicles: usize,
    /// Tonnes each engine pulls besides itself.
    trailing: f32,
}

impl Haul {
    fn of(consist: &Consist, acceleration: f32) -> Self {
        let mass = |car: &Car| car.mass + car.cargo;
        let cars = consist.cars.iter();
        let trailing: f32 = cars.filter(|car| car.engine.is_none()).map(mass).sum();
        let engines = consist.cars.iter().filter(|car| car.engine.is_some());
        Self {
            speed: consist.speed().abs() as f32,
            acceleration,
            vehicles: consist.cars.len(),
            trailing: trailing / engines.count().max(1) as f32,
        }
    }

    /// The part of its greatest force an engine of `mass` tonnes gives, 0 to 1.
    fn effort(&self, mass: f32, max_force: f32, max_speed: f32) -> f32 {
        if self.acceleration < 0.0 || max_force <= 0.0 || max_speed <= 0.0 {
            return 0.0;
        }
        // The game mixes metres per second with mph here, and tonnes with pounds.
        let rolling = max_force * self.speed / max_speed * (self.vehicles as f32 * 0.5 + 1.0);
        let gaining = self.acceleration * (mass + self.trailing);
        ((rolling + gaining) / max_force).min(1.0)
    }
}

/// Writes how fast the wheels turn against how fast the train goes: 1, as the physics has no
/// wheel slip. A script that is left with 0 takes the wheels for locked and gives no power.
fn show_grip(controls: &mut ControlSet) {
    controls.apply("Wheelslip", 1.0);
}

/// Writes a value of power unit `index` of an engine: into `name` for the first, `name`2, `name`3,
/// ... for the others.
fn write_unit(controls: &mut ControlSet, name: &str, index: usize, value: f32) {
    match index {
        0 => controls.apply(name, value),
        _ => controls.apply(&format!("{name}{}", index + 1), value),
    }
}

/// Writes how fast power unit `index` turns: `RPM` as it is, `RpmDial` as a part of its `max`
/// (spec: `physics.md`, speedometer).
fn show_rpm(controls: &mut ControlSet, index: usize, rpm: f32, max: f32) {
    write_unit(controls, "RPM", index, rpm);
    if max > 0.0 {
        write_unit(controls, "RpmDial", index, rpm / max);
    }
}

/// Moves the speed of a power unit on for `seconds` at this part of its engine's force.
fn turn(rpm: f32, unit: &PowerUnit, effort: f32, speed: f32, seconds: f32) -> f32 {
    let target = unit.aim(effort, speed);
    // The game takes this step twice a frame.
    let step = 2.0 * unit.rpm_rate.max(0.0) * seconds;
    rpm + (target - rpm).clamp(-step, step)
}

impl Drive {
    /// Writes how fast each engine of the player's train goes and the current it draws. The game
    /// does this for every engine, every tick (`cEngineSimLocoBase::update` runs the controller,
    /// IDA 0x180c41410): cab dials, sounds and scripts of each car read their own.
    pub(super) fn show_speed_gauges(&mut self, seconds: f32, throttle: f32, driving: bool) {
        let effort = self.consist.effort();
        let acceleration = self.consist.acceleration() as f32;
        for (index, (unit, car)) in self.fleet.iter_mut().zip(&self.consist.cars).enumerate() {
            let max_force = match &car.engine {
                Some(Engine::Electric(it)) => Some(it.max_force),
                Some(Engine::Diesel(it)) => Some(it.max_force),
                Some(Engine::Geared(it)) => Some(it.max_force),
                None => None,
            };
            // A driving trailer pulls nothing, and its cab still has a speedometer.
            if max_force.is_none() && index != self.driver {
                continue;
            }
            let speed = self.consist.car_speed(index).abs() as f32;
            let dials = &unit.opened.dials;
            let effort = if car.powered { effort } else { 0.0 };
            let current = max_force
                .filter(|_| dials.max_current != 0.0)
                .map(|max| dials.current(effort, throttle, max));
            if let Some(Engine::Diesel(engine)) = &car.engine {
                let throttle = if driving { throttle } else { 0.0 };
                dials.turn(&mut unit.rpm, engine, speed, throttle, seconds);
            }
            let mut object = unit.object.borrow_mut();
            let controls = &mut object.controls;
            match &car.engine {
                Some(Engine::Diesel(_)) => {
                    for (index, (rpm, kind)) in unit.rpm.iter().zip(&dials.units).enumerate() {
                        show_rpm(controls, index, *rpm, kind.max_rpm);
                    }
                }
                Some(Engine::Geared(engine)) => {
                    for (index, unit) in engine.units.iter().enumerate() {
                        show_rpm(controls, index, unit.rpm(), unit.max_rpm);
                    }
                }
                _ => {}
            }
            controls.apply("Speedometer", speed);
            controls.apply("SpeedometerMPH", speed * 2.236_936);
            controls.apply("SpeedometerKPH", speed * 3.6);
            controls.apply("Accelerometer", acceleration);
            show_grip(controls);
            if let Some(current) = current {
                controls.apply("Ammeter", current);
            }
        }
    }
}

impl Other {
    /// Shows on its engines' gauges how it goes.
    pub(super) fn show_gauges(&mut self, seconds: f32) {
        let speed = self.consist.speed() as f32;
        let gained = (speed.abs() - self.last_speed.abs()) / seconds;
        let acceleration = if speed < 0.0 { -gained } else { gained };
        self.last_speed = speed;
        let haul = Haul::of(&self.consist, gained);
        for (unit, car) in self.fleet.iter_mut().zip(&self.consist.cars) {
            let object = &mut unit.object.borrow_mut();
            object.state.acceleration = acceleration;
            let (max_force, max_speed) = match &car.engine {
                Some(Engine::Electric(it)) => (it.max_force, it.max_speed),
                Some(Engine::Diesel(it)) => (it.max_force, it.max_speed),
                Some(Engine::Geared(it)) => (it.max_force, it.max_speed),
                None => continue,
            };
            let effort = haul.effort(car.mass + car.cargo, max_force, max_speed);
            let dials = &unit.opened.dials;
            let force = max_force * effort;
            let controls = &mut object.controls;
            controls.apply("TractiveEffort", if speed < 0.0 { -force } else { force });
            controls.apply("Current", effort * dials.max_current);
            for (index, (rpm, kind)) in unit.rpm.iter_mut().zip(&dials.units).enumerate() {
                *rpm = turn(*rpm, kind, effort, speed.abs(), seconds);
                write_unit(controls, "RPM", index, *rpm);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HAUL: Haul = Haul {
        speed: 0.0,
        acceleration: 0.0,
        vehicles: 4,
        trailing: 100.0,
    };

    #[test]
    fn effort_is_full_pulling_away_part_at_speed_and_none_braking() {
        let effort = |speed, acceleration| {
            let haul = Haul {
                speed,
                acceleration,
                ..HAUL
            };
            haul.effort(40.0, 15.0, 100.0)
        };
        assert_eq!(effort(0.0, 0.0), 0.0);
        assert_eq!(effort(5.0, 0.5), 1.0);
        assert!((effort(20.0, 0.0) - 0.6).abs() < 1e-6);
        assert_eq!(effort(20.0, -0.5), 0.0);
    }

    #[test]
    fn a_power_unit_takes_its_time_and_is_off_below_its_own_speed() {
        let unit = PowerUnit {
            idle_rpm: 600.0,
            max_rpm: 1600.0,
            rpm_rate: 100.0,
            activation_speed: 0.0,
        };
        assert_eq!(turn(600.0, &unit, 1.0, 0.0, 1.0), 800.0);
        assert_eq!(turn(1550.0, &unit, 1.0, 0.0, 1.0), 1600.0);
        assert_eq!(turn(700.0, &unit, 0.0, 10.0, 1.0), 600.0);
        let late = PowerUnit {
            activation_speed: 20.0,
            ..unit
        };
        assert_eq!(turn(100.0, &late, 1.0, 5.0, 1.0), 0.0);
    }

    #[test]
    fn an_engine_turns_as_fast_as_the_driver_asks() {
        let dials = Dials {
            units: vec![PowerUnit {
                idle_rpm: 500.0,
                max_rpm: 1500.0,
                rpm_rate: 100.0,
                activation_speed: 0.0,
            }],
            max_power: 1000.0,
            ..Dials::default()
        };
        let mut engine = Diesel {
            max_force: 10.0,
            max_speed: 100.0,
            power: 1000.0,
            thyristor: false,
            time_to_max_force: 0.0,
            force_by_speed: Curve::new(Vec::new()),
            force_by_throttle: Curve::new(Vec::new()),
        };
        let after = |engine: &Diesel, from, speed, throttle| {
            let mut rpm = [from];
            dials.turn(&mut rpm, engine, speed, throttle, 0.5);
            rpm[0]
        };
        assert_eq!(after(&engine, 500.0, 0.0, 1.0), 550.0);
        assert_eq!(after(&engine, 1460.0, 0.0, 1.0), 1480.0);
        assert_eq!(after(&engine, 520.0, 0.0, 0.0), 510.0);
        // 44.48 kN at 10 m/s are 445 of 746 kW: it stops short of its fastest.
        engine.thyristor = true;
        assert!((after(&engine, 1096.5, 10.0, 1.0) - 1096.5).abs() < 0.5);
    }

    #[test]
    fn the_wheels_turn_with_the_train() {
        let wheelslip = controls::Setting::new("Wheelslip", 0.0, 3.0, 0.0);
        let mut controls = ControlSet::new(vec![wheelslip]);
        show_grip(&mut controls);
        assert_eq!(controls.value("Wheelslip"), Some(1.0));
    }

    #[test]
    fn each_power_unit_writes_its_own_rpm_controls() {
        let control = |name| controls::Setting::new(name, 0.0, 3000.0, 0.0);
        let names = ["RPM", "RPM2", "RpmDial", "RpmDial2"];
        let mut controls = ControlSet::new(names.map(control).to_vec());
        show_rpm(&mut controls, 0, 800.0, 1600.0);
        show_rpm(&mut controls, 1, 1200.0, 1600.0);
        assert_eq!(controls.value("RPM"), Some(800.0));
        assert_eq!(controls.value("RPM2"), Some(1200.0));
        assert_eq!(controls.value("RpmDial"), Some(0.5));
        assert_eq!(controls.value("RpmDial2"), Some(0.75));
    }

    #[test]
    fn the_throttle_curve_holds_down_the_current_shown() {
        let mut dials = Dials {
            max_current: 1000.0,
            ..Dials::default()
        };
        // 10 000 lbf is 44.48 kN, so half of it is 22.24.
        let max_force = 10.0;
        assert_eq!(dials.current(-0.8, 1.0, max_force), 800.0);
        dials.current_limit = Curve::new(vec![[0.0, 0.0], [100.0, 22.241_108]]);
        assert!((dials.current(0.8, 1.0, max_force) - 500.0).abs() < 0.01);
        assert!((dials.current(0.8, 0.5, max_force) - 250.0).abs() < 0.01);
        assert!((dials.current(0.1, 1.0, max_force) - 100.0).abs() < 0.01);
    }
}

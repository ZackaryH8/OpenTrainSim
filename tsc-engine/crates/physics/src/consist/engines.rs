//! What each kind of engine pulls with: gearboxes, engine limits, and a car's pull at a speed.

use super::*;

impl GearUnit {
    pub fn new(idle_rpm: f32, max_rpm: f32, rpm_rate: f32, gears: Vec<Gear>) -> Self {
        Self {
            idle_rpm,
            max_rpm,
            rpm_rate,
            gears,
            rpm: idle_rpm,
            gear: 0,
        }
    }

    pub fn gear(&self) -> usize {
        self.gear
    }

    pub fn rpm(&self) -> f32 {
        self.rpm
    }

    pub(super) fn top(&self, gear: usize) -> f32 {
        gear.checked_sub(1)
            .and_then(|index| self.gears.get(index))
            .map_or(0.0, |gear| gear.top_speed)
    }

    /// Picks the gear and moves the RPM (spec: Traction: diesel-geared).
    pub(super) fn update(&mut self, dt: f32, speed: f32, throttle: f32, driving: bool) {
        let wheel = MPH_FACTOR * speed;
        // ASSUMPTION(Q31): the auto-shift thresholds are the ones in the spec: up when `2.25|v|`
        // reaches the gear's top speed, down below the previous gear's; with no throttle one gear
        // down per update. From neutral it takes the lowest gear that is not out of range.
        if throttle > 0.0 {
            let mut gear = self.gear.max(1);
            while gear < self.gears.len() && wheel >= self.top(gear) {
                gear += 1;
            }
            while gear > 1 && wheel < self.top(gear - 1) {
                gear -= 1;
            }
            self.gear = gear.min(self.gears.len());
        } else {
            self.gear = self.gear.saturating_sub(1);
        }
        let target = if self.gear > 0 && !driving {
            let top = self.top(self.gear);
            if top > 0.0 {
                (wheel / top * self.max_rpm).clamp(self.idle_rpm, self.max_rpm)
            } else {
                self.idle_rpm
            }
        } else {
            self.idle_rpm + throttle * (self.max_rpm - self.idle_rpm)
        };
        let step = self.rpm_rate * dt;
        self.rpm += (target - self.rpm).clamp(-step, step);
        self.rpm = self.rpm.max(self.idle_rpm);
    }

    /// The unit's force, kN (spec: Traction: diesel-geared, rule 3).
    pub(super) fn force(&self, speed: f32, driving: bool, proportion: &Curve) -> f32 {
        let Some(gear) = self.gear.checked_sub(1).and_then(|i| self.gears.get(i)) else {
            return 0.0;
        };
        if !driving || self.max_rpm <= 0.0 || MPH_FACTOR * speed >= gear.top_speed {
            return 0.0;
        }
        let share = if proportion.is_empty() {
            1.0
        } else {
            let low = self.top(self.gear - 1);
            let span = gear.top_speed - low;
            if span > 0.0 {
                proportion.at((MPH_SCALE * speed - low) / span)
            } else {
                1.0
            }
        };
        self.rpm / self.max_rpm * share * gear.effort
    }
}

impl Geared {
    pub(super) fn keep(&mut self, archive: &mut Archive) {
        archive.value("force", &mut self.force);
        archive.each("unit", &mut self.units, |archive, unit| {
            archive.value("rpm", &mut unit.rpm);
            archive.value("gear", &mut unit.gear);
            unit.gear = unit.gear.min(unit.gears.len());
        });
    }

    #[allow(clippy::too_many_arguments)]
    pub fn new(
        max_force: f32,
        max_continuous_force: f32,
        max_speed: f32,
        thyristor: bool,
        time_to_max_force: f32,
        force_by_throttle: Curve,
        gear_proportion: Curve,
        units: Vec<GearUnit>,
    ) -> Self {
        Self {
            max_force,
            max_continuous_force,
            max_speed,
            thyristor,
            time_to_max_force,
            force_by_throttle,
            gear_proportion,
            units,
            automatic: true,
            force: 0.0,
        }
    }

    pub(super) fn update(&mut self, dt: f32, speed: f32, throttle: f32, driving: bool) {
        let mut total = 0.0;
        for unit in &mut self.units {
            unit.update(dt, speed, throttle, driving);
            total += unit.force(speed, driving, &self.gear_proportion);
        }
        let mut limit = NEWTONS_PER_POUND_FORCE * self.max_force;
        if self.max_continuous_force > 0.0 {
            limit = limit.min(NEWTONS_PER_POUND_FORCE * self.max_continuous_force);
        }
        total = total.min(limit);
        if !self.thyristor && !self.force_by_throttle.is_empty() {
            total = total.min(self.force_by_throttle.at(100.0 * throttle));
        }
        self.force = total.max(0.0);
    }
}

impl Engine {
    pub(super) fn max_force(&self) -> f32 {
        match self {
            Self::Electric(engine) => engine.max_force,
            Self::Diesel(engine) => engine.max_force,
            Self::Geared(engine) => engine.max_force,
        }
    }

    pub(super) fn max_speed(&self) -> f32 {
        match self {
            Self::Electric(engine) => engine.max_speed,
            Self::Diesel(engine) => engine.max_speed,
            Self::Geared(engine) => engine.max_speed,
        }
    }

    /// `MaxForce` and `TimeToGetToMaxForce` for engines whose force builds up.
    pub(super) fn ramp(&self) -> Option<(f32, f32)> {
        match self {
            Self::Electric(_) => None,
            Self::Diesel(engine) => Some((engine.max_force, engine.time_to_max_force)),
            Self::Geared(engine) => Some((engine.max_force, engine.time_to_max_force)),
        }
    }
}

impl Car {
    /// `Mass` 0 counts as 40 tonnes.
    pub(super) fn blueprint_mass(&self) -> f32 {
        if self.mass == 0.0 { 40.0 } else { self.mass }
    }

    pub(super) fn total_mass(&self) -> f32 {
        self.blueprint_mass() + self.cargo
    }

    /// The force this vehicle's engine wants to give at `speed` and `throttle`, kN, before
    /// build-up and the reduction near top speed. 0 without an engine.
    pub(super) fn pull(&self, speed: f64, throttle: f32) -> f32 {
        let speed = speed.abs() as f32;
        match &self.engine {
            None => 0.0,
            Some(Engine::Electric(engine)) => {
                throttle * engine.force_by_speed.at(MPH_FACTOR * speed)
            }
            Some(Engine::Geared(engine)) => engine.force,
            Some(Engine::Diesel(engine)) => {
                let by_speed = engine.force_by_speed.at(MPH_FACTOR * speed);
                // ASSUMPTION(Q17): the unit power is the flat `MaxPowerAtRail` sum; the game's
                // `0.7457*MaxPower*1.25*(1.4x-0.6x^2)` of the RPM fraction `x` needs the idle RPM.
                let by_power = if speed > 0.0 {
                    engine.power / speed
                } else {
                    f32::INFINITY
                };
                let mut force = by_speed.min(by_power);
                if engine.thyristor {
                    // The throttle scales the `MaxForce` limit, not the curve.
                    force = force.min(throttle * NEWTONS_PER_POUND_FORCE * engine.max_force);
                } else if !engine.force_by_throttle.is_empty() {
                    force = force.min(engine.force_by_throttle.at(100.0 * throttle));
                } else {
                    force *= throttle;
                }
                force
            }
        }
    }
}

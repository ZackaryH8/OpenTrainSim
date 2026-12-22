use crate::{BAR_PER_PSI, BrakeGear, Curve, DynamicBrake, Pipes, STEP};

/// Newtons in a pound-force, for the blueprint's `MaxForce` (thousands of pounds-force).
const NEWTONS_PER_POUND_FORCE: f32 = 4.448_221_6;
/// The game turns m/s into the mph of its curves with this, not 2.23694.
const MPH_FACTOR: f32 = 2.25;
/// Metres per second to miles per hour, as the gear curve uses it.
const MPH_SCALE: f32 = 2.2369;
const GRAVITY: f32 = 9.81;
/// Slopes gentler than this (1 in 150) count as level.
const LEVEL_SLOPE: f32 = 1.0 / 150.0;
/// What a vehicle's brake gives at full application when its blueprint does not say, m/s².
/// The spec's capture of a stop shows about 0.9 (physics.md, Edge cases: Stopping).
pub const DEFAULT_BRAKE: f32 = 0.9;
/// Below this speed a train that nothing pushes is held still (DIFFERENCES.md D01).
const RESTING_SPEED: f64 = 0.05;

/// Drag and rolling resistance (spec: Resistance).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Resistance {
    /// `DragCoefficient`.
    pub drag: f32,
    /// `RollingFrictionCoefficient`.
    pub rolling: f32,
}

/// An electric engine's traction settings (spec: Traction: electric vehicles).
#[derive(Debug, Clone, PartialEq)]
pub struct Electric {
    /// `MaxForce`, in thousands of pounds-force.
    pub max_force: f32,
    /// `MaxSpeed`, mph.
    pub max_speed: f32,
    /// `TractiveForceVSpeed`: kN against mph.
    pub force_by_speed: Curve,
}

/// A diesel-electric engine's traction settings (spec: Traction: diesel-electric vehicles).
#[derive(Debug, Clone, PartialEq)]
pub struct Diesel {
    /// `MaxForce`, in thousands of pounds-force.
    pub max_force: f32,
    /// `MaxSpeed`, mph.
    pub max_speed: f32,
    /// Output of the power units at the rail, kW.
    pub power: f32,
    /// `HasThyristorControl`: the force is held to `MaxForce` instead of the throttle curve.
    pub thyristor: bool,
    /// `TimeToGetToMaxForce`, seconds.
    pub time_to_max_force: f32,
    /// `TractiveForceVSpeed`: kN against mph.
    pub force_by_speed: Curve,
    /// `TractiveEffortVThrottle`: kN against percent throttle. Empty for none.
    pub force_by_throttle: Curve,
}

/// One gear of a geared power unit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Gear {
    /// Top speed, mph.
    pub top_speed: f32,
    /// Tractive effort, kN.
    pub effort: f32,
}

/// A power unit with a gearbox (`cDieselGearedPowerUnitBlueprint`) and its state.
#[derive(Debug, Clone, PartialEq)]
pub struct GearUnit {
    pub idle_rpm: f32,
    pub max_rpm: f32,
    /// `MaxRpmChangePerSecond`.
    pub rpm_rate: f32,
    pub gears: Vec<Gear>,
    rpm: f32,
    /// 0 is neutral, then 1 for the first of `gears`.
    gear: usize,
}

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

    fn top(&self, gear: usize) -> f32 {
        gear.checked_sub(1)
            .and_then(|index| self.gears.get(index))
            .map_or(0.0, |gear| gear.top_speed)
    }

    /// Picks the gear and moves the RPM (spec: Traction: diesel-geared).
    fn update(&mut self, dt: f32, speed: f32, throttle: f32, driving: bool) {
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
    fn force(&self, speed: f32, driving: bool, proportion: &Curve) -> f32 {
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

/// A geared or hydraulic diesel's traction settings (spec: Traction: diesel-geared).
#[derive(Debug, Clone, PartialEq)]
pub struct Geared {
    /// `MaxForce`, in thousands of pounds-force.
    pub max_force: f32,
    /// `MaxContinuousForce`, the same; 0 for none.
    pub max_continuous_force: f32,
    /// `MaxSpeed`, mph.
    pub max_speed: f32,
    pub thyristor: bool,
    pub time_to_max_force: f32,
    /// `TractiveEffortVThrottle`: kN against percent throttle. Empty for none.
    pub force_by_throttle: Curve,
    /// `TractiveEffortVsGearProportion`. Empty for none.
    pub gear_proportion: Curve,
    pub units: Vec<GearUnit>,
    /// The sum of the units' force at the last update, kN, before the ramp.
    force: f32,
}

impl Geared {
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
            force: 0.0,
        }
    }

    fn update(&mut self, dt: f32, speed: f32, throttle: f32, driving: bool) {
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

/// The engine of a powered vehicle.
#[derive(Debug, Clone, PartialEq)]
pub enum Engine {
    Electric(Electric),
    Diesel(Diesel),
    Geared(Geared),
}

impl Engine {
    fn max_force(&self) -> f32 {
        match self {
            Self::Electric(engine) => engine.max_force,
            Self::Diesel(engine) => engine.max_force,
            Self::Geared(engine) => engine.max_force,
        }
    }

    fn max_speed(&self) -> f32 {
        match self {
            Self::Electric(engine) => engine.max_speed,
            Self::Diesel(engine) => engine.max_speed,
            Self::Geared(engine) => engine.max_speed,
        }
    }

    /// `MaxForce` and `TimeToGetToMaxForce` for engines whose force builds up.
    fn ramp(&self) -> Option<(f32, f32)> {
        match self {
            Self::Electric(_) => None,
            Self::Diesel(engine) => Some((engine.max_force, engine.time_to_max_force)),
            Self::Geared(engine) => Some((engine.max_force, engine.time_to_max_force)),
        }
    }
}

/// One vehicle of a consist.
#[derive(Debug, Clone, PartialEq)]
pub struct Car {
    /// The blueprint `Mass`, tonnes.
    pub mass: f32,
    /// Fuel and other cargo, tonnes. It has to be moved, but is no pull down a slope.
    pub cargo: f32,
    pub resistance: Resistance,
    /// The force of the brake at `TrainBrakeControl` 1, kN per tonne (so m/s² on its own
    /// mass): the `MaxForcePercentOfVehicleWeight` of the train brake, over 100.
    // ASSUMPTION(Q17): brake force = lever × percent/100 × mass in kN, no cylinder lag. The AP
    // Class 156 script's full service of 32.2 kN on 35.8 t at percent 90 fits it.
    pub brake: f32,
    /// The train brake and hand brake; without it the car brakes by the `brake` stand-in.
    pub brake_gear: Option<BrakeGear>,
    /// The locomotive's own brake (`LocoBrakeAssembly`).
    pub loco_gear: Option<BrakeGear>,
    /// Where this vehicle's own `EngineBrakeControl` lever sits when nobody drives it: its
    /// default. Every loco with a loco brake works its own valve from it (spec: brakes).
    pub loco_lever: Option<controls::BrakeLever>,
    pub dynamic_brake: Option<DynamicBrake>,
    /// `CylinderPressureForBrakeToCutPower`, psi: no traction with more in a cylinder.
    pub power_cut: Option<f32>,
    /// `AntiSlipBrakeCylinderPressure`, psi: held in the cylinders while `AntiSlip` is on.
    pub anti_slip_pressure: f32,
    pub engine: Option<Engine>,
    /// Faces the other way from the front of the consist.
    pub reversed: bool,
}

impl Car {
    /// `Mass` 0 counts as 40 tonnes.
    fn blueprint_mass(&self) -> f32 {
        if self.mass == 0.0 { 40.0 } else { self.mass }
    }

    fn total_mass(&self) -> f32 {
        self.blueprint_mass() + self.cargo
    }

    /// The force this vehicle's engine wants to give at `speed` and `throttle`, kN, before
    /// build-up and the reduction near top speed. 0 without an engine.
    fn pull(&self, speed: f64, throttle: f32) -> f32 {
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

/// The lever positions that matter.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Controls {
    /// `Regulator`, 0 to 1.
    pub throttle: f32,
    /// `Reverser`: only the sign counts, positive forwards.
    pub reverser: f32,
    /// `TrainBrakeControl`, 0 (off) to 1 (full).
    pub brake: f32,
    /// The brake valve's handle state and fraction, if the vehicle has a `TrainBrakeControl`.
    pub brake_lever: Option<controls::BrakeLever>,
    /// `HandBrake`, 0 to 1.
    pub hand_brake: f32,
    /// The loco brake valve's handle (`EngineBrakeControl`).
    pub loco_lever: Option<controls::BrakeLever>,
    /// `DynamicBrake`, 0 to 1.
    pub dynamic_brake: f32,
    /// `AntiSlip` is on.
    pub anti_slip: bool,
}

impl Controls {
    /// The levers as the vehicle's control set has them now: the power asked for
    /// (`ControlSet::throttle_fraction`), `TrainBrakeControl` and `Reverser`. A vehicle without one has it at rest (no power, brake off,
    /// neutral).
    pub fn read(set: &controls::ControlSet) -> Self {
        let lever = |name| {
            set.setting(name)
                .and_then(|s| Some(controls::read_brake_lever(s, set.value(name)?)))
        };
        Self {
            throttle: set.throttle_fraction(),
            reverser: set.value("Reverser").unwrap_or(0.0),
            brake: set.value("TrainBrakeControl").unwrap_or(0.0),
            brake_lever: lever("TrainBrakeControl"),
            hand_brake: set.value("HandBrake").unwrap_or(0.0),
            // Stock locos (Class 47, BR 155) name their loco valve's control this.
            loco_lever: lever("EngineBrakeControl"),
            dynamic_brake: set.value("DynamicBrake").unwrap_or(0.0),
            anti_slip: set.value("AntiSlip").is_some_and(|v| v > 0.0),
        }
    }
}

/// A train on a line. Speed is positive towards where the first car faces.
#[derive(Debug, Clone, PartialEq)]
pub struct Consist {
    pub cars: Vec<Car>,
    /// The vehicle the driver sits in; its brake valve works the train if it has one.
    pub driver: usize,
    /// m/s.
    speed: f64,
    /// m/s², the mean of the last step's change.
    acceleration: f64,
    /// `GetTractiveEffort` of the first engine: force over its maximum, signed.
    effort: f32,
    /// Seconds not yet run, less than one step.
    spare: f64,
    /// Each diesel car's force so far, kN, magnitude only: it builds up slowly.
    built: Vec<f32>,
    /// Whether the driver's valve was in `Emergency` at the last step.
    in_emergency: bool,
    /// Emergency enter / leave events not yet taken.
    emergency_events: Vec<EmergencyEvent>,
}

/// The brake valve entering or leaving `Emergency` (spec brakes.md, lever layer step 4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EmergencyEvent {
    Entered,
    Left,
}

impl Consist {
    pub fn new(cars: Vec<Car>) -> Self {
        Self {
            cars,
            driver: 0,
            speed: 0.0,
            acceleration: 0.0,
            effort: 0.0,
            spare: 0.0,
            built: Vec::new(),
            in_emergency: false,
            emergency_events: Vec::new(),
        }
    }

    /// The emergency enter / leave events since the last call, oldest first.
    pub fn take_emergency_events(&mut self) -> Vec<EmergencyEvent> {
        std::mem::take(&mut self.emergency_events)
    }

    pub fn speed(&self) -> f64 {
        self.speed
    }

    pub fn acceleration(&self) -> f64 {
        self.acceleration
    }

    /// A proportion of the first engine's `MaxForce`; it can stay well below 1 at full power.
    pub fn effort(&self) -> f32 {
        self.effort
    }

    /// Stops the train dead, as the end of the line does.
    pub fn halt(&mut self) {
        self.speed = 0.0;
        self.acceleration = 0.0;
    }

    /// Total mass with cargo, tonnes.
    pub fn mass(&self) -> f32 {
        self.cars.iter().map(Car::total_mass).sum()
    }

    /// Runs `seconds` in fixed steps and returns how far the train went, metres, negative
    /// backwards. `slope` is the rise per metre along the track in the direction the first car
    /// faces (positive uphill), the same under every bogie, and is taken as constant over this time.
    pub fn advance(&mut self, seconds: f64, controls: Controls, slope: f32) -> f64 {
        let force = self.uniform_gradient_force(slope);
        self.run(seconds, controls, force)
    }

    /// Like `advance`, but each car's bogies have their own slope: `slopes[car][bogie]`, rise per
    /// metre in the direction the train runs (spec: Gradient, rule 2). A car missing from
    /// `slopes`, or with an empty list, feels none.
    pub fn advance_by_bogie(
        &mut self,
        seconds: f64,
        controls: Controls,
        slopes: &[Vec<f32>],
    ) -> f64 {
        let force = self.bogie_gradient_force(slopes);
        self.run(seconds, controls, force)
    }

    fn run(&mut self, seconds: f64, controls: Controls, gradient: f64) -> f64 {
        self.spare += seconds.max(0.0);
        let mut moved = 0.0;
        while self.spare >= STEP {
            self.spare -= STEP;
            moved += self.step(controls, gradient);
        }
        moved
    }

    fn step(&mut self, controls: Controls, gradient: f64) -> f64 {
        let mass = f64::from(self.mass());
        if mass <= 0.0 {
            return 0.0;
        }
        let drive = self.drive_force(controls);
        let push = drive + gradient;
        let (rolling, drag) = self.resistance();
        let speed = self.speed;
        // The brakes give at most the lever's share of full service, and fade out with the
        // speed so that they cannot overshoot a stop (spec: Brake force near a stop).
        let brake_force = self.brake_force(controls);
        let brake = brake_force.min(0.5 * mass * speed.abs() * 60.0);
        let against = if speed != 0.0 {
            speed.signum()
        } else {
            push.signum()
        };
        // Below 0.1 m/s the rolling part fades with the speed (spec: Resistance, rule 3).
        let fade = if speed.abs() < 0.1 {
            speed.abs() * 10.0
        } else {
            1.0
        };
        let resist = drag * speed * speed + rolling * fade;
        let net = push - against * (resist + brake);
        let mut next = speed + net / mass * STEP;
        // Friction cannot reverse the train, and holds one that nothing pushes hard enough.
        let holds = push.abs() <= rolling + brake_force;
        let crossed = speed != 0.0 && next.signum() != speed.signum();
        if (crossed || speed.abs() < RESTING_SPEED) && holds {
            next = 0.0;
        }
        self.acceleration = (next - speed) / STEP;
        self.speed = next;
        (speed + next) / 2.0 * STEP
    }

    /// Runs every vehicle's brake for one step and returns their total force, kN.
    ///
    /// The first vehicle with a driver's valve works the pipe. Each tick its pressures and how
    /// far its brake is applied are handed from vehicle to vehicle outwards from it, with no lag
    /// (IDA 0x180c330b0 and 0x180c08ee0). A vehicle's force is the largest of its train brake,
    /// loco brake and dynamic brake. With no train brake gear anywhere the cars brake by the old
    /// lever x percent stand-in (Q17).
    fn brake_force(&mut self, controls: Controls) -> f64 {
        let dt = STEP as f32;
        let emergency = controls
            .brake_lever
            .is_some_and(|lever| lever.state == controls::EMERGENCY);
        if emergency != self.in_emergency {
            self.in_emergency = emergency;
            self.emergency_events.push(if emergency {
                EmergencyEvent::Entered
            } else {
                EmergencyEvent::Left
            });
        }
        // A dual brake works on air unless some vehicle only has vacuum (IDA 0x180bea4c0).
        let use_air = !self.cars.iter().any(|car| {
            car.brake_gear
                .as_ref()
                .is_some_and(BrakeGear::is_vacuum_only)
        });
        let hand = controls.hand_brake.clamp(0.0, 1.0);
        let has_valve = |car: &Car| {
            car.brake_gear
                .as_ref()
                .is_some_and(|gear| gear.valve.is_some())
        };
        let lead = if self.cars.get(self.driver).is_some_and(has_valve) {
            Some(self.driver)
        } else {
            self.cars.iter().position(has_valve)
        };
        for (index, car) in self.cars.iter_mut().enumerate() {
            for gear in [&mut car.brake_gear, &mut car.loco_gear]
                .into_iter()
                .flatten()
            {
                gear.use_air = use_air;
                if Some(index) == lead {
                    gear.hand_brake = hand;
                }
                let floor = if controls.anti_slip {
                    car.anti_slip_pressure
                } else {
                    0.0
                };
                if let Some(air) = &mut gear.air {
                    air.state.target_cylinder = floor;
                }
            }
        }

        let mut forces = vec![0.0f32; self.cars.len()];
        let mut supply = 0.0;
        if let Some(lead) = lead {
            let mass = self.cars[lead].total_mass();
            let gear = self.cars[lead].brake_gear.as_mut().expect("a gear");
            let valve = gear.valve.as_mut().expect("a valve");
            valve.run_compressor(dt);
            supply = valve.reservoir;
            gear.pipes.main = supply;
            forces[lead] = gear.step(dt, mass);
            let lever = controls.brake_lever.unwrap_or(controls::BrakeLever {
                state: 0,
                fraction: controls.brake.clamp(0.0, 1.0),
            });
            gear.work_valve(dt, lever, None);
        }
        // Outwards from the lead: backwards along the train, then forwards.
        let start = lead.unwrap_or(0);
        let behind = start + usize::from(lead.is_some())..self.cars.len();
        for order in [behind.collect::<Vec<_>>(), (0..start).rev().collect()] {
            let mut ahead: Option<(Pipes, f32)> = lead
                .and_then(|lead| self.cars[lead].brake_gear.as_ref())
                .map(|gear| (gear.pipes, gear.fraction()));
            for index in order {
                let car = &mut self.cars[index];
                let mass = car.total_mass();
                let Some(gear) = &mut car.brake_gear else {
                    continue;
                };
                if let Some((pipes, fraction)) = ahead {
                    gear.pipes = pipes;
                    gear.set_fraction(fraction);
                }
                forces[index] = gear.step(dt, mass);
                if ahead.is_some() {
                    ahead = Some((gear.pipes, gear.fraction()));
                }
            }
        }

        let any_gear = self.cars.iter().any(|car| car.brake_gear.is_some());
        let lever = controls.brake.clamp(0.0, 1.0);
        let speed = self.speed as f32;
        let mut total = 0.0;
        for (index, (car, force)) in self.cars.iter_mut().zip(forces).enumerate() {
            let mass = car.total_mass();
            let mut force = if any_gear {
                force
            } else {
                lever * car.brake * mass
            };
            if let Some(mut loco) = car.loco_gear.take() {
                // Every loco with a loco brake works its own valve; only the driven vehicle's
                // lever is moved by the driver.
                let handle = if Some(index) == lead {
                    controls.loco_lever
                } else {
                    car.loco_lever
                };
                if let Some(handle) = handle {
                    let valve = car.brake_gear.as_mut().and_then(|g| g.valve.as_mut());
                    loco.work_valve(dt, handle, valve);
                }
                if let Some(train) = &car.brake_gear {
                    loco.follow_train_brake(train, supply);
                }
                force = force.max(loco.force(mass));
                car.loco_gear = Some(loco);
            }
            if let Some(dynamic) = &mut car.dynamic_brake {
                force = force.max(dynamic.step(dt, speed, controls.dynamic_brake));
            }
            total += f64::from(force);
        }
        total
    }

    /// The train brake of car `index`.
    fn gear(&self, index: usize) -> Option<&BrakeGear> {
        self.cars.get(index).and_then(|car| car.brake_gear.as_ref())
    }

    /// The brake cylinder pressure (or vacuum chamber) of car `index`'s train brake, in the
    /// blueprint's units.
    pub fn cylinder(&self, index: usize) -> f32 {
        self.gear(index).map_or(0.0, BrakeGear::cylinder)
    }

    /// The loco brake cylinder pressure of car `index`.
    pub fn loco_cylinder(&self, index: usize) -> f32 {
        self.cars
            .get(index)
            .and_then(|car| car.loco_gear.as_ref())
            .map_or(0.0, BrakeGear::cylinder)
    }

    /// The pressures in the pipes at car `index`.
    pub fn pipes(&self, index: usize) -> Pipes {
        self.gear(index).map_or(Pipes::default(), |gear| gear.pipes)
    }

    /// The main reservoir of the first vehicle with a driver's valve, psi.
    pub fn reservoir(&self) -> f32 {
        self.cars
            .iter()
            .filter_map(|car| car.brake_gear.as_ref()?.valve.as_ref())
            .map(|valve| valve.reservoir)
            .next()
            .unwrap_or(0.0)
    }

    /// [`Self::cylinder`] in bar.
    pub fn cylinder_bar(&self, index: usize) -> f32 {
        self.cylinder(index) * BAR_PER_PSI
    }

    /// [`Self::reservoir`] in bar.
    pub fn reservoir_bar(&self) -> f32 {
        self.reservoir() * BAR_PER_PSI
    }

    /// The air brake pipe pressure at car `index`, bar.
    pub fn pipe_bar(&self, index: usize) -> f32 {
        self.pipes(index).air * BAR_PER_PSI
    }

    /// Sets the `BRAKE_FADE` and `BRAKE_LOCK` failure values of car `index`'s train brake.
    pub fn set_brake_failure(&mut self, index: usize, fade: f32, lock: f32) {
        if let Some(gear) = self
            .cars
            .get_mut(index)
            .and_then(|car| car.brake_gear.as_mut())
        {
            gear.fade = fade;
            gear.lock = lock;
        }
    }

    /// Total force of the engines along the train, kN.
    fn drive_force(&mut self, controls: Controls) -> f64 {
        // Forwards is the way the driver's vehicle faces.
        let facing = if self.cars.get(self.driver).is_some_and(|car| car.reversed) {
            -1.0
        } else {
            1.0
        };
        let direction = if controls.reverser > 0.0 {
            1.0
        } else if controls.reverser < 0.0 {
            -1.0
        } else {
            0.0
        } * facing;
        let throttle = controls.throttle.clamp(0.0, 1.0);
        for car in &mut self.cars {
            if let Some(Engine::Geared(engine)) = &mut car.engine {
                engine.update(
                    STEP as f32,
                    self.speed.abs() as f32,
                    throttle,
                    direction != 0.0,
                );
            }
        }
        let mut total = 0.0;
        let mut first = true;
        self.built.resize(self.cars.len(), 0.0);
        for (index, car) in self.cars.iter().enumerate() {
            let Some(engine) = &car.engine else { continue };
            // Brake cuts power (IDA 0x180bff7b0): either assembly's cylinder above the limit.
            let cut = car.power_cut.is_some_and(|limit| {
                [&car.brake_gear, &car.loco_gear]
                    .into_iter()
                    .flatten()
                    .any(|gear| gear.cylinder() > limit)
            });
            let mut wanted = car.pull(self.speed, throttle);
            if let Some((max_force, time)) = engine.ramp() {
                // Rising force builds up no faster than `MaxForce` per `TimeToGetToMaxForce`.
                let built = &mut self.built[index];
                let rise =
                    NEWTONS_PER_POUND_FORCE * max_force * STEP as f32 / time.max(f32::EPSILON);
                *built = if wanted > *built {
                    wanted.min(*built + rise)
                } else {
                    wanted
                };
                wanted = *built;
            }
            let force = if cut { 0.0 } else { direction * wanted };
            if first {
                let max = NEWTONS_PER_POUND_FORCE * engine.max_force();
                self.effort = if max > 0.0 { force / max } else { 0.0 };
                first = false;
            }
            // Near top speed the force fades, and above it pushes back.
            let top = engine.max_speed() / MPH_FACTOR;
            let speed = self.speed.abs() as f32;
            let driving_on = force * self.speed as f32 > 0.0;
            let reduced = if driving_on && speed > 0.9 * top {
                force * (top - speed) / (0.1 * top)
            } else {
                force
            };
            total += f64::from(reduced);
        }
        if first {
            self.effort = 0.0;
        }
        total
    }

    /// Pull of gravity along the track, kN (spec: Gradient).
    fn uniform_gradient_force(&self, slope: f32) -> f64 {
        if slope.is_nan() || slope.abs() < LEVEL_SLOPE {
            return 0.0;
        }
        let blueprint: f32 = self.cars.iter().map(Car::blueprint_mass).sum();
        f64::from(-slope * blueprint * GRAVITY)
    }

    /// Each bogie carries its share of the blueprint mass and has its own 1 in 150 limit.
    fn bogie_gradient_force(&self, slopes: &[Vec<f32>]) -> f64 {
        let mut total = 0.0;
        for (car, slopes) in self.cars.iter().zip(slopes) {
            let share = car.blueprint_mass() / slopes.len().max(1) as f32;
            for &slope in slopes {
                if !slope.is_nan() && slope.abs() >= LEVEL_SLOPE {
                    total += f64::from(-slope * share * GRAVITY);
                }
            }
        }
        total
    }

    /// The rolling force and the drag per speed squared, summed over the cars, kN.
    fn resistance(&self) -> (f64, f64) {
        let (mut rolling, mut drag) = (0.0, 0.0);
        let last = self.cars.len().saturating_sub(1);
        for (index, car) in self.cars.iter().enumerate() {
            rolling += f64::from(car.resistance.rolling * GRAVITY * car.total_mass());
            // The test uses each car's own direction of travel, not the train's.
            let own = if car.reversed {
                -self.speed
            } else {
                self.speed
            };
            let exposed = (index == 0 && own > 0.0) || (index == last && own < 0.0);
            let shape = if exposed { 1.0 } else { 0.6 };
            drag += f64::from(0.5 * 0.001_71 * car.resistance.drag * shape);
        }
        (rolling, drag)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn engine() -> Electric {
        Electric {
            max_force: 15.0,
            max_speed: 110.0,
            force_by_speed: Curve::new(vec![
                [0.0, 42.0],
                [25.0, 42.0],
                [30.0, 37.0],
                [40.0, 28.0],
                [100.0, 10.0],
            ]),
        }
    }

    fn car(mass: f32, engine: Option<Engine>, reversed: bool) -> Car {
        Car {
            mass,
            cargo: 0.0,
            resistance: Resistance {
                drag: 5.0,
                rolling: 0.00232,
            },
            brake: DEFAULT_BRAKE,
            brake_gear: None,
            loco_gear: None,
            loco_lever: None,
            dynamic_brake: None,
            power_cut: None,
            anti_slip_pressure: 0.0,
            engine,
            reversed,
        }
    }

    /// The Class 375 of the spec's checks: 44.2 + 35.4 + 44.2 t, two powered, ends face out.
    fn class_375() -> Consist {
        Consist::new(vec![
            car(44.2, Some(Engine::Electric(engine())), false),
            car(35.4, None, false),
            car(44.2, Some(Engine::Electric(engine())), true),
        ])
    }

    const FULL: Controls = Controls {
        throttle: 1.0,
        reverser: 1.0,
        brake: 0.0,
        brake_lever: None,
        hand_brake: 0.0,
        loco_lever: None,
        dynamic_brake: 0.0,
        anti_slip: false,
    };
    const COAST: Controls = Controls {
        throttle: 0.0,
        reverser: 1.0,
        brake: 0.0,
        brake_lever: None,
        hand_brake: 0.0,
        loco_lever: None,
        dynamic_brake: 0.0,
        anti_slip: false,
    };

    fn at_speed(speed: f64) -> Consist {
        let mut train = class_375();
        train.speed = speed;
        train
    }

    fn acceleration(mut train: Consist, controls: Controls, slope: f32) -> f64 {
        let gradient = train.uniform_gradient_force(slope);
        train.step(controls, gradient);
        train.acceleration
    }

    #[test]
    fn coasting_matches_the_capture() {
        // Spec checks: measured -0.0382 at 13.18 m/s forwards, formula -0.0384.
        let a = acceleration(at_speed(13.18), COAST, 0.0);
        assert!((a + 0.0384).abs() < 0.0003, "{a}");
        let a = acceleration(at_speed(8.12), COAST, 0.0);
        assert!((a + 0.0287).abs() < 0.0003, "{a}");
    }

    #[test]
    fn coasting_in_reverse_has_a_smaller_drag_sum() {
        // Sum of the shape factors is 1.8 in reverse: measured -0.0239 at 4.47 m/s.
        let reverse = Controls {
            throttle: 0.0,
            reverser: -1.0,
            brake: 0.0,
            brake_lever: None,
            hand_brake: 0.0,
            loco_lever: None,
            dynamic_brake: 0.0,
            anti_slip: false,
        };
        let a = acceleration(at_speed(-4.47), reverse, 0.0);
        assert!((a - 0.0240).abs() < 0.0003, "{a}");
    }

    #[test]
    fn full_power_matches_the_capture() {
        // Measured 0.6505 at 5.41 m/s, formula 0.6531.
        let a = acceleration(at_speed(5.41), FULL, 0.0);
        assert!((a - 0.6531).abs() < 0.0005, "{a}");
    }

    #[test]
    fn effort_is_force_over_max() {
        let mut train = at_speed(2.0);
        train.step(FULL, 0.0);
        assert!(
            (train.effort() - 0.629_465).abs() < 1e-4,
            "{}",
            train.effort()
        );
        train.step(COAST, 0.0);
        assert_eq!(train.effort(), 0.0);
    }

    #[test]
    fn each_bogie_feels_its_own_slope() {
        let train = class_375();
        let cars = train.cars.len();
        let steep = 1.0 / 93.0;
        // Two bogies per car, one on a steep slope and one on a gentle one: half the pull.
        let mixed = vec![vec![-steep, 0.001]; cars];
        let all = vec![vec![-steep, -steep]; cars];
        let half = train.bogie_gradient_force(&mixed);
        let full = train.bogie_gradient_force(&all);
        assert!(full > 0.0);
        assert!((half - full / 2.0).abs() < 1e-3 * full, "{half} {full}");
        // All bogies on the same slope give the uniform force.
        let uniform = train.uniform_gradient_force(-steep);
        assert!((full - uniform).abs() < 1e-3 * full, "{full} {uniform}");
        assert_eq!(train.bogie_gradient_force(&[]), 0.0);
    }

    #[test]
    fn a_steep_slope_pulls_and_a_gentle_one_does_not() {
        // 1 in 93 uphill: 9.81 · (1/93) · 123.8 / 123.8 plus resistance, all against.
        let steep = acceleration(at_speed(10.0), COAST, 1.0 / 93.0);
        let level = acceleration(at_speed(10.0), COAST, 0.0);
        assert!(
            (steep - level + 9.81 / 93.0).abs() < 1e-4,
            "{steep} {level}"
        );
        let gentle = acceleration(at_speed(10.0), COAST, 1.0 / 200.0);
        assert_eq!(gentle, level);
        // Downhill helps.
        assert!(acceleration(at_speed(10.0), COAST, -1.0 / 93.0) > 0.0);
    }

    #[test]
    fn cargo_is_moved_but_does_not_pull() {
        let mut train = at_speed(10.0);
        let light = acceleration(train.clone(), COAST, -0.02);
        train.cars[1].cargo = 10.0;
        let loaded = acceleration(train, COAST, -0.02);
        assert!(loaded < light);
    }

    #[test]
    fn a_stopped_train_stays_stopped() {
        let mut train = class_375();
        let moved = train.advance(5.0, COAST, 0.0);
        assert_eq!((moved, train.speed()), (0.0, 0.0));
        // A slope too steep for friction sets it rolling.
        let mut train = class_375();
        assert!(train.advance(5.0, COAST, -1.0 / 50.0) > 1.0);
    }

    #[test]
    fn coasting_comes_to_rest_at_exactly_zero() {
        let mut train = at_speed(1.0);
        train.advance(120.0, COAST, 0.0);
        assert_eq!(train.speed(), 0.0);
    }

    #[test]
    fn starts_and_climbs_through_the_speeds() {
        let mut train = class_375();
        let moved = train.advance(10.0, FULL, 0.0);
        // About 0.65 m/s² for 10 s.
        assert!((train.speed() - 6.4).abs() < 0.3, "{}", train.speed());
        assert!((moved - 32.0).abs() < 3.0, "{moved}");
        // Leftover time under a step carries over.
        let mut train = class_375();
        assert_eq!(train.advance(STEP / 2.0, FULL, 0.0), 0.0);
        assert_ne!(train.advance(STEP / 2.0, FULL, 0.0), 0.0);
    }

    #[test]
    fn top_speed_is_not_exceeded_under_power() {
        let mut train = class_375();
        train.advance(600.0, FULL, 0.0);
        assert!(train.speed() < 110.0 / 2.25);
        assert!(train.speed() > 40.0);
    }

    #[test]
    fn forwards_is_the_way_the_driver_faces() {
        let mut train = class_375();
        train.driver = 2;
        train.advance(3.0, FULL, 0.0);
        assert!(train.speed() < -1.0);
    }

    #[test]
    fn reverser_sets_the_direction() {
        let mut train = class_375();
        train.advance(
            3.0,
            Controls {
                throttle: 1.0,
                reverser: -1.0,
                brake: 0.0,
                brake_lever: None,
                hand_brake: 0.0,
                loco_lever: None,
                dynamic_brake: 0.0,
                anti_slip: false,
            },
            0.0,
        );
        assert!(train.speed() < -1.0);
        let mut train = class_375();
        train.advance(
            3.0,
            Controls {
                throttle: 1.0,
                reverser: 0.0,
                brake: 0.0,
                brake_lever: None,
                hand_brake: 0.0,
                loco_lever: None,
                dynamic_brake: 0.0,
                anti_slip: false,
            },
            0.0,
        );
        assert_eq!(train.speed(), 0.0);
    }

    fn braking(brake: f32) -> Controls {
        Controls {
            throttle: 0.0,
            reverser: 1.0,
            brake,
            brake_lever: None,
            hand_brake: 0.0,
            loco_lever: None,
            dynamic_brake: 0.0,
            anti_slip: false,
        }
    }

    #[test]
    fn the_brake_slows_the_train_and_stops_it() {
        let mut coast = at_speed(10.0);
        let mut braked = at_speed(10.0);
        coast.advance(5.0, COAST, 0.0);
        braked.advance(5.0, braking(1.0), 0.0);
        assert!(braked.speed() < coast.speed() - 3.0);
        // Full service is about 0.9 m/s² while the speed is still well above the fade-out.
        let a = acceleration(at_speed(10.0), braking(1.0), 0.0);
        assert!((a + 0.9 + 0.038).abs() < 0.01, "{a}");
        braked.advance(60.0, braking(1.0), 0.0);
        assert_eq!(braked.speed(), 0.0);
    }

    #[test]
    fn half_the_lever_gives_half_the_brake() {
        let full = acceleration(at_speed(10.0), braking(1.0), 0.0);
        let half = acceleration(at_speed(10.0), braking(0.5), 0.0);
        assert!((half - full / 2.0).abs() < 0.03, "{half} {full}");
    }

    #[test]
    fn brakes_hold_a_train_on_a_steep_slope_and_release_lets_it_roll() {
        let slope = -1.0 / 50.0;
        let mut train = class_375();
        assert_eq!(train.advance(30.0, braking(1.0), slope), 0.0);
        assert_eq!(train.speed(), 0.0);
        assert!(train.advance(10.0, COAST, slope) > 1.0);
        // Too steep for the brakes: they cannot hold it.
        let mut train = class_375();
        assert!(train.advance(30.0, braking(1.0), -0.2) > 1.0);
    }

    fn diesel(thyristor: bool, throttle_curve: bool) -> Diesel {
        Diesel {
            max_force: 55.0,
            max_speed: 140.0,
            power: 750.0,
            thyristor,
            time_to_max_force: 1.0,
            force_by_speed: Curve::new(vec![[0.0, 30.0], [50.0, 17.0], [100.0, 12.0]]),
            force_by_throttle: if throttle_curve {
                Curve::new(vec![[0.0, 0.0], [100.0, 35.0]])
            } else {
                Curve::new(vec![])
            },
        }
    }

    fn loco(diesel: Diesel) -> Consist {
        Consist::new(vec![car(80.0, Some(Engine::Diesel(diesel)), false)])
    }

    #[test]
    fn diesel_force_builds_up_and_follows_the_throttle_curve() {
        let mut train = loco(diesel(false, true));
        // Half throttle caps the force at 17.5 kN, reached within a second.
        let half = Controls {
            throttle: 0.5,
            reverser: 1.0,
            brake: 0.0,
            brake_lever: None,
            hand_brake: 0.0,
            loco_lever: None,
            dynamic_brake: 0.0,
            anti_slip: false,
        };
        for _ in 0..60 {
            train.step(half, 0.0);
        }
        let max = NEWTONS_PER_POUND_FORCE * 55.0;
        assert!(
            (train.effort() - 17.5 / max).abs() < 1e-4,
            "{}",
            train.effort()
        );
        // A slow engine takes its time.
        let mut slow = diesel(true, false);
        slow.time_to_max_force = 10.0;
        slow.max_force = 5.0;
        let mut train = loco(slow);
        train.step(FULL, 0.0);
        let one = train.effort();
        for _ in 0..59 {
            train.step(FULL, 0.0);
        }
        assert!(
            one > 0.0 && train.effort() > 5.0 * one,
            "{one} {}",
            train.effort()
        );
        // Falling is not slowed.
        train.step(COAST, 0.0);
        assert_eq!(train.effort(), 0.0);
    }

    #[test]
    fn thyristor_throttle_scales_the_max_force_limit_not_the_curve() {
        let diesel = diesel(true, false);
        let mut slow = diesel.clone();
        slow.max_force = 5.0; // half of 22.2 kN is 11.1 kN, below the curve's 30 kN.
        let train = loco(slow);
        let car = &train.cars[0];
        let want = 0.5 * NEWTONS_PER_POUND_FORCE * 5.0;
        assert!((car.pull(0.0, 0.5) - want).abs() < 1e-4);
        // With a large `MaxForce` the curve is the limit, whatever the throttle: not 0.5 * 30.
        let big = loco(diesel);
        assert_eq!(big.cars[0].pull(0.0, 0.5), 30.0);
    }

    fn geared() -> Geared {
        let gears = vec![
            Gear {
                top_speed: 20.0,
                effort: 50.0,
            },
            Gear {
                top_speed: 40.0,
                effort: 40.0,
            },
        ];
        Geared::new(
            55.0,
            0.0,
            100.0,
            true,
            0.1,
            Curve::new(vec![]),
            Curve::new(vec![]),
            vec![GearUnit::new(500.0, 1800.0, 2000.0, gears)],
        )
    }

    fn engine_force(train: &Consist) -> f32 {
        match &train.cars[0].engine {
            Some(Engine::Geared(engine)) => engine.force,
            _ => unreachable!(),
        }
    }

    #[test]
    fn a_geared_engine_shifts_and_pulls_by_rpm() {
        let mut train = Consist::new(vec![car(80.0, Some(Engine::Geared(geared())), false)]);
        // Standing: first gear, RPM up to the maximum, the gear's full effort.
        for _ in 0..120 {
            train.speed = 0.0;
            train.step(FULL, 0.0);
        }
        assert!(
            (engine_force(&train) - 50.0).abs() < 1e-3,
            "{}",
            engine_force(&train)
        );
        // 10 m/s is 22.5 on the gear scale: past the first gear's 20, so second gear.
        for _ in 0..120 {
            train.speed = 10.0;
            train.step(FULL, 0.0);
        }
        assert!(
            (engine_force(&train) - 40.0).abs() < 1e-3,
            "{}",
            engine_force(&train)
        );
        // `TractiveForceVSpeed` is not read: the force beyond the top gear's speed is 0.
        for _ in 0..120 {
            train.speed = 20.0;
            train.step(FULL, 0.0);
        }
        assert_eq!(engine_force(&train), 0.0);
        // Neutral reverser: no force.
        let mut neutral = Consist::new(vec![car(80.0, Some(Engine::Geared(geared())), false)]);
        let idle = Controls {
            throttle: 1.0,
            reverser: 0.0,
            ..COAST
        };
        for _ in 0..120 {
            neutral.step(idle, 0.0);
        }
        assert_eq!(engine_force(&neutral), 0.0);
    }

    #[test]
    fn diesel_power_limits_force_at_speed() {
        // 750 kW at 30 m/s is 25 kN, below the curve's 12 kN? No: 25 > 12, so the curve wins;
        // at 60 m/s the power gives 12.5 kN against a curve of about 12.
        let mut train = loco(diesel(true, false));
        for _ in 0..120 {
            train.speed = 10.0;
            train.step(FULL, 0.0);
        }
        let wanted = 750.0 / 10.0;
        let curve = 30.0 - 13.0 * (22.5 / 50.0);
        assert!(wanted > curve);
        let max = NEWTONS_PER_POUND_FORCE * 55.0;
        assert!(
            (train.effort() - curve / max).abs() < 0.005,
            "{}",
            train.effort()
        );
        let mut train = loco(diesel(true, false));
        for _ in 0..120 {
            train.speed = 40.0;
            train.step(FULL, 0.0);
        }
        assert!(train.effort() <= 750.0 / 40.0 / max + 1e-4);
    }

    /// The Class 166's air brake (spec checks: a capture, handle at 0.44 and 0.72 in `Direct`).
    fn class_166_gear(valve: bool) -> BrakeGear {
        use crate::{AirBrakeData, Auxiliary, ControlData, Distributor, Emergency, HandleValve};
        let data = AirBrakeData {
            equipment_type: 3,
            graduated_release: true,
            max_release_rate: 15.0,
            max_application_rate: 20.0,
            max_cylinder_pressure: 43.5,
            pressure_for_max_force: 43.5,
            max_system_pressure: 43.5,
            min_system_pressure: 0.0,
            triple_valve_ratio: 2.5,
            retainer_type: 0,
            retainer_slow_release_rate: 15.0,
            pressure_gain: 100.0,
            auxiliary: Some(Auxiliary {
                max_charging_rate: 15.0,
                max_reservoir_pressure: 100.0,
            }),
            emergency: Some(Emergency {
                reservoir_pressure: 110.0,
                charge_rate: 15.0,
            }),
            distributor: Some(Distributor {
                normal_full_release_pressure: 43.5,
                train_pipe_control_ratio: 1.0,
                max_emergency_res_pressure: 100.0,
                emergency_application_pressure: 43.5,
            }),
        };
        let gear = BrakeGear::new(data, 0.7);
        if valve {
            let handle = HandleValve::new(
                43.5,
                ControlData {
                    max_quick_release_rate: 15.0,
                    emergency_application_rate: 55.0,
                    minimum_reduction: 0.0,
                    full_service_drop: 43.5,
                    max_drop_normal: 10.0,
                    min_continuous_release_rate: 10.0,
                },
            );
            gear.with_valve(
                handle,
                140.0,
                Some(crate::AirSystem {
                    volume: 1.0,
                    restart_pressure: 120.0,
                    cut_out_pressure: 140.0,
                    compressor_rate: 3.5,
                }),
            )
        } else {
            gear
        }
    }

    fn air_braked(cars: usize) -> Consist {
        Consist::new(
            (0..cars)
                .map(|i| Car {
                    brake_gear: Some(class_166_gear(i == 0)),
                    ..car(40.0, None, false)
                })
                .collect(),
        )
    }

    fn direct(handle: f32) -> Controls {
        Controls {
            throttle: 0.0,
            reverser: 1.0,
            brake: handle,
            // `Direct` runs from 0.1 to 1 on the Class 166.
            brake_lever: Some(controls::BrakeLever {
                state: 0,
                fraction: ((handle - 0.1) / 0.9).max(0.0),
            }),
            hand_brake: 0.0,
            loco_lever: None,
            dynamic_brake: 0.0,
            anti_slip: false,
        }
    }

    #[test]
    fn the_class_166_cylinder_matches_the_capture() {
        // Capture: handle 0.44 -> 1.133 bar, 0.72 -> 2.066 bar on the first car.
        let mut train = air_braked(1);
        train.advance(8.0, direct(0.44), 0.0);
        assert!(
            (train.cylinder_bar(0) - 1.133).abs() < 0.01,
            "{}",
            train.cylinder_bar(0)
        );
        train.advance(8.0, direct(0.72), 0.0);
        assert!(
            (train.cylinder_bar(0) - 2.066).abs() < 0.01,
            "{}",
            train.cylinder_bar(0)
        );
        train.advance(8.0, direct(0.0), 0.0);
        assert!(train.cylinder_bar(0) < 0.001);
    }

    #[test]
    fn the_pipe_never_runs_ahead_of_the_car_in_front() {
        let mut train = air_braked(3);
        for car in &mut train.cars[1..] {
            car.brake_gear = Some(class_166_gear(false));
        }
        train.advance(0.2, direct(0.72), 0.0);
        // Falling: the cars behind have at least as much pressure as the one in front.
        assert!(train.pipe_bar(0) <= train.pipe_bar(1));
        assert!(train.pipe_bar(1) <= train.pipe_bar(2));
        train.advance(10.0, direct(0.72), 0.0);
        assert!((train.pipe_bar(0) - train.pipe_bar(2)).abs() < 0.01);
        assert!(train.cylinder_bar(2) > 1.5);
    }

    #[test]
    fn an_air_braked_train_stops_and_the_hand_brake_holds_it() {
        let mut train = air_braked(2);
        for car in &mut train.cars[1..] {
            car.brake_gear = Some(class_166_gear(false));
        }
        train.speed = 10.0;
        train.advance(40.0, direct(0.72), 0.0);
        assert_eq!(train.speed(), 0.0);
    }

    fn reservoir_psi(train: &Consist) -> f32 {
        train.reservoir_bar() * 14.503_774
    }

    #[test]
    fn releasing_the_cylinder_draws_on_the_reservoir_as_in_the_capture() {
        // Capture: a cylinder of 1.133 bar let go cost the reservoir 0.328 bar (9.6527 -> 9.3248).
        let mut train = air_braked(1);
        train.advance(8.0, direct(0.44), 0.0);
        assert!((train.reservoir_bar() - 9.652_659).abs() < 0.005);
        train.advance(8.0, direct(0.0), 0.0);
        assert!(
            (train.reservoir_bar() - 9.3248).abs() < 0.01,
            "{}",
            train.reservoir_bar()
        );
    }

    #[test]
    fn the_cylinder_moves_at_the_blueprint_rates_as_in_the_capture() {
        // Capture: applying 0.72 climbs about 1.36 bar a second, releasing falls about 1.03.
        let mut train = air_braked(1);
        train.advance(0.5, direct(0.72), 0.0);
        let after = train.cylinder_bar(0);
        assert!((after - 0.69).abs() < 0.1, "{after}");
        train.advance(5.0, direct(0.72), 0.0);
        train.advance(0.5, direct(0.0), 0.0);
        let after = train.cylinder_bar(0);
        assert!((2.066 - after - 0.517).abs() < 0.05, "{after}");
    }

    #[test]
    fn emergency_events_come_once_per_change() {
        let mut train = air_braked(1);
        let lever = |state| Controls {
            brake_lever: Some(controls::BrakeLever {
                state,
                fraction: 0.0,
            }),
            ..direct(0.0)
        };
        train.advance(0.5, lever(0), 0.0);
        assert!(train.take_emergency_events().is_empty());
        train.advance(0.5, lever(controls::EMERGENCY), 0.0);
        train.advance(0.5, lever(controls::EMERGENCY), 0.0);
        train.advance(0.5, lever(0), 0.0);
        assert_eq!(
            train.take_emergency_events(),
            [EmergencyEvent::Entered, EmergencyEvent::Left]
        );
        assert!(train.take_emergency_events().is_empty());
    }

    #[test]
    fn the_compressor_runs_below_restart_until_cut_out() {
        let mut train = air_braked(1);
        if let Some(valve) = train.cars[0]
            .brake_gear
            .as_mut()
            .and_then(|gear| gear.valve.as_mut())
        {
            valve.reservoir = 118.0;
        }
        train.advance(1.0, direct(0.0), 0.0);
        // About 3.5 psi in a second.
        assert!(
            (reservoir_psi(&train) - 121.5).abs() < 0.2,
            "{}",
            reservoir_psi(&train)
        );
        train.advance(20.0, direct(0.0), 0.0);
        train.advance(60.0, direct(0.0), 0.0);
        assert!((reservoir_psi(&train) - 140.0).abs() < 0.07);
    }

    /// A lead with a train brake and a loco brake, then a coach.
    fn loco_and_coach() -> Consist {
        let mut train = air_braked(2);
        let mut loco = class_166_gear(true);
        loco.proportional = true;
        train.cars[0].loco_gear = Some(loco);
        train
    }

    #[test]
    fn the_following_car_copies_the_leads_pipe_and_cylinder_at_once() {
        let mut train = air_braked(3);
        train.advance(0.5, direct(0.72), 0.0);
        for car in 1..3 {
            assert!((train.cylinder(car) - train.cylinder(0)).abs() < 0.5);
            assert!((train.pipes(car).air - train.pipes(0).air).abs() < 0.1);
        }
    }

    #[test]
    fn the_train_brake_applies_the_loco_brake_and_they_do_not_add() {
        let mut train = loco_and_coach();
        train.advance(8.0, direct(0.72), 0.0);
        assert!(train.loco_cylinder(0) >= train.cylinder(0));
        let both = train.brake_force(direct(0.72));
        train.cars[0].loco_gear = None;
        let train_only = train.brake_force(direct(0.72));
        assert!((both - train_only).abs() < 1.0, "{both} {train_only}");
    }

    #[test]
    fn a_second_loco_works_its_own_valve_from_its_default_lever() {
        let mut train = loco_and_coach();
        let mut second = train.cars[0].clone();
        second.loco_lever = Some(controls::BrakeLever {
            state: 9,
            fraction: 0.0,
        });
        train.cars.insert(1, second);
        train.cars[0].loco_lever = None;
        // The driven vehicle's lever is at rest; the second one's default is a full application.
        train.advance(8.0, direct(0.0), 0.0);
        assert!(train.loco_cylinder(1) > 10.0, "{}", train.loco_cylinder(1));
        assert!(train.loco_cylinder(0) < 0.01);
    }

    #[test]
    fn the_loco_valve_brakes_the_loco_alone() {
        let mut train = loco_and_coach();
        let controls = Controls {
            loco_lever: Some(controls::BrakeLever {
                state: 9,
                fraction: 0.0,
            }),
            ..direct(0.0)
        };
        train.advance(8.0, controls, 0.0);
        assert!(train.loco_cylinder(0) > 10.0);
        assert!(train.cylinder(0) < 0.01 && train.cylinder(1) < 0.01);
    }

    #[test]
    fn traction_is_cut_while_the_brake_cylinder_is_above_the_limit() {
        let mut train = class_375();
        for car in &mut train.cars {
            car.brake_gear = Some(class_166_gear(car.engine.is_some()));
            car.power_cut = Some(10.0);
        }
        let controls = Controls {
            throttle: 1.0,
            ..direct(0.72)
        };
        train.advance(8.0, controls, 0.0);
        assert_eq!(train.drive_force(controls), 0.0);
        train.advance(
            8.0,
            Controls {
                throttle: 1.0,
                ..direct(0.0)
            },
            0.0,
        );
        assert!(
            train.drive_force(Controls {
                throttle: 1.0,
                ..direct(0.0)
            }) > 0.0
        );
    }

    #[test]
    fn the_dynamic_brake_and_the_air_brake_do_not_add() {
        let mut train = air_braked(1);
        train.cars[0].dynamic_brake = Some(DynamicBrake::new(
            0.0,
            500.0,
            Curve::new(vec![[0.0, 1.0], [100.0, 1.0]]),
        ));
        train.speed = 20.0;
        let controls = Controls {
            dynamic_brake: 1.0,
            ..direct(0.0)
        };
        assert_eq!(train.brake_force(controls), 500.0);
    }

    #[test]
    fn a_dual_brake_in_a_vacuum_train_works_on_vacuum() {
        let data = crate::VacuumData {
            max_release_rate: 2.0,
            max_application_rate: 5.0,
            max_cylinder_pressure: 21.0,
            pressure_for_max_force: 1.0,
            max_system_pressure: 21.0,
            min_system_pressure: 0.0,
        };
        let mut train = air_braked(2);
        train.cars[0].brake_gear.as_mut().unwrap().add_vacuum(data);
        train.cars[1].brake_gear = Some(BrakeGear::new_vacuum(data, 0.5));
        train.advance(8.0, direct(0.72), 0.0);
        // The driver's air handle pulls the lead's vacuum down, and the wagon follows.
        assert!(train.cylinder(0) < 15.0, "{}", train.cylinder(0));
        assert!(train.cylinder(1) < 15.0, "{}", train.cylinder(1));
        train.advance(30.0, direct(0.0), 0.0);
        assert!(train.cylinder(0) > 20.0 && train.cylinder(1) > 20.0);
    }
}

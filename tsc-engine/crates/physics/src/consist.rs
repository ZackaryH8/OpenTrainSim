//! A consist: its cars, how it is pulled and braked, and how fast it goes (spec: `physics.md`, `brakes.md`).
//!
//! This file holds the data and the step. The children: `engines` is what each engine pulls with,
//! `braking` the brake system, `forces` traction, slope and resistance, `couplers` the slack
//! between the cars and what passes through it, and `joining` trains that meet, couple and part.

use saves::Archive;

use crate::{BAR_PER_PSI, BrakeGear, Curve, DynamicBrake, Pipes, STEP};

mod braking;
mod couplers;
mod engines;
mod forces;
mod joining;

pub use couplers::Coupler;
use couplers::{Body, solve};
pub use joining::{Contact, Meeting};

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
    /// The gearbox needs no lever.
    pub automatic: bool,
    /// The sum of the units' force at the last update, kN, before the ramp.
    force: f32,
}

/// The engine of a powered vehicle.
#[derive(Debug, Clone, PartialEq)]
pub enum Engine {
    Electric(Electric),
    Diesel(Diesel),
    Geared(Geared),
}

/// What works the train brake of a vehicle whose blueprint names no control.
pub const TRAIN_BRAKE_CONTROL: &str = "TrainBrakeControl";
/// The same of the loco brake.
pub const LOCO_BRAKE_CONTROL: &str = "EngineBrakeControl";

/// One vehicle of a consist.
#[derive(Debug, Clone, PartialEq)]
pub struct Car {
    /// The blueprint `Mass`, tonnes.
    pub mass: f32,
    /// Fuel and other cargo, tonnes. It has to be moved, but is no pull down a slope.
    pub cargo: f32,
    pub resistance: Resistance,
    /// The force of the brake with its control at 1, kN per tonne (so m/s² on its own
    /// mass): the `MaxForcePercentOfVehicleWeight` of the train brake, over 100.
    // ASSUMPTION(Q17): brake force = lever × percent/100 × mass in kN, no cylinder lag. The AP
    // Class 156 script's full service of 32.2 kN on 35.8 t at percent 90 fits it.
    pub brake: f32,
    /// The train brake and hand brake; without it the car brakes by the `brake` stand-in.
    pub brake_gear: Option<BrakeGear>,
    /// The locomotive's own brake (`LocoBrakeAssembly`).
    pub loco_gear: Option<BrakeGear>,
    /// Where the lever of this vehicle's own loco brake sits when nobody drives it: its
    /// default. Every loco with a loco brake works its own valve from it (spec: brakes).
    pub loco_lever: Option<controls::BrakeLever>,
    pub dynamic_brake: Option<DynamicBrake>,
    /// `CylinderPressureForBrakeToCutPower`, psi: no traction with more in a cylinder.
    pub power_cut: Option<f32>,
    /// `AntiSlipBrakeCylinderPressure`, psi: held in the cylinders while `AntiSlip` is on.
    pub anti_slip_pressure: f32,
    pub engine: Option<Engine>,
    /// Has a `Powered` bogie. Without one the engine runs but its force reaches no wheel, as on
    /// the trailers of a unit whose cars all share one engine simulation.
    pub powered: bool,
    /// Faces the other way from the front of the consist.
    pub reversed: bool,
}

impl Car {
    /// The control that works the train brake: the one the brake's blueprint names, which need not
    /// be the lever the driver moves (spec: brakes, "The lever layer").
    pub fn train_brake_control(&self) -> &str {
        let gear = self.brake_gear.as_ref();
        gear.and_then(|gear| gear.control.as_deref())
            .unwrap_or(TRAIN_BRAKE_CONTROL)
    }

    /// The control that works the loco brake.
    pub fn loco_brake_control(&self) -> &str {
        let gear = self.loco_gear.as_ref();
        gear.and_then(|gear| gear.control.as_deref())
            .unwrap_or(LOCO_BRAKE_CONTROL)
    }

    fn keep(&mut self, archive: &mut Archive) {
        archive.value("cargo", &mut self.cargo);
        let gear = self.brake_gear.iter_mut();
        archive.each("train-brake", gear, |archive, gear| gear.keep(archive));
        let gear = self.loco_gear.iter_mut();
        archive.each("loco-brake", gear, |archive, gear| gear.keep(archive));
        let brake = self.dynamic_brake.iter_mut();
        archive.each("dynamic-brake", brake, |archive, brake| brake.keep(archive));
        if let Some(Engine::Geared(engine)) = &mut self.engine {
            archive.section("geared", |archive| engine.keep(archive));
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
    /// [`Car::train_brake_control`], 0 (off) to 1 (full).
    pub brake: f32,
    /// The brake valve's handle state and fraction, if the vehicle has that control.
    pub brake_lever: Option<controls::BrakeLever>,
    /// The loco brake valve's handle ([`Car::loco_brake_control`]).
    pub loco_lever: Option<controls::BrakeLever>,
    /// `DynamicBrake`, 0 to 1.
    pub dynamic_brake: f32,
    /// `AntiSlip` is on.
    pub anti_slip: bool,
}

impl Controls {
    /// The levers as the control set of the driven `car` has them now: the power asked for
    /// (`ControlSet::throttle_fraction`), the controls of its brakes and `Reverser`. A vehicle
    /// without one has it at rest (no power, brake off, neutral).
    pub fn read(set: &controls::ControlSet, car: Option<&Car>) -> Self {
        let train_brake = car.map_or(TRAIN_BRAKE_CONTROL, Car::train_brake_control);
        let loco_brake = car.map_or(LOCO_BRAKE_CONTROL, Car::loco_brake_control);
        let lever = |name: &str| {
            set.setting(name)
                .and_then(|s| Some(controls::read_brake_lever(s, set.value(name)?)))
        };
        Self {
            throttle: set.throttle_fraction(),
            reverser: set.value("Reverser").unwrap_or(0.0),
            brake: set.value(train_brake).unwrap_or(0.0),
            brake_lever: lever(train_brake),
            loco_lever: lever(loco_brake),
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
    /// The driver sits in the cab at the back of that vehicle.
    pub rear_cab: bool,
    /// Nobody drives it: no valve works the pipe, and each car's brake keeps to itself.
    unmanned: bool,
    /// The speed of each car, m/s.
    speeds: Vec<f64>,
    /// What joins each car to the next one.
    couplers: Vec<Coupler>,
    /// How far each coupler is open, metres.
    gaps: Vec<f64>,
    /// The driven car's, m/s², the mean of the last step's change.
    acceleration: f64,
    /// `GetTractiveEffort` of the first engine: force over its maximum, signed.
    effort: f32,
    /// Seconds not yet run, less than one step.
    spare: f64,
    /// Seconds of whole steps run.
    ran: f64,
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
    /// A train standing still, its cars joined without slack.
    pub fn new(cars: Vec<Car>) -> Self {
        Self {
            speeds: vec![0.0; cars.len()],
            couplers: Vec::new(),
            gaps: Vec::new(),
            cars,
            driver: 0,
            rear_cab: false,
            unmanned: false,
            acceleration: 0.0,
            effort: 0.0,
            spare: 0.0,
            ran: 0.0,
            built: Vec::new(),
            in_emergency: false,
            emergency_events: Vec::new(),
        }
    }

    /// Saves how the train moves and its brakes and engines, or puts them back. The cars have to be
    /// there already.
    pub fn keep(&mut self, archive: &mut Archive) {
        let cars = self.cars.len();
        archive.value("unmanned", &mut self.unmanned);
        archive.value("rear-cab", &mut self.rear_cab);
        archive.values("speeds", &mut self.speeds);
        archive.values("gaps", &mut self.gaps);
        archive.values("built", &mut self.built);
        archive.value("acceleration", &mut self.acceleration);
        archive.value("effort", &mut self.effort);
        archive.value("spare", &mut self.spare);
        archive.value("ran", &mut self.ran);
        archive.value("in-emergency", &mut self.in_emergency);
        archive.each("car", &mut self.cars, |archive, car| car.keep(archive));
        self.speeds.resize(cars, 0.0);
        self.gaps.truncate(cars.saturating_sub(1));
        self.built.truncate(cars);
        self.spare = self.spare.clamp(0.0, crate::STEP);
    }

    /// The emergency enter / leave events since the last call, oldest first.
    pub fn take_emergency_events(&mut self) -> Vec<EmergencyEvent> {
        std::mem::take(&mut self.emergency_events)
    }

    /// What joins each car to the next one, front to back, closed as far as they go. Cars left
    /// over are joined without slack.
    pub fn set_couplers(&mut self, couplers: Vec<Coupler>) {
        self.gaps = couplers.iter().map(|coupler| coupler.limit(0.0)).collect();
        self.couplers = couplers;
    }

    /// How far each car stands from the next one, metres between their coupling pivots.
    pub fn gaps(&self) -> &[f64] {
        &self.gaps
    }

    /// One car's own speed, positive towards where the first car faces.
    pub fn car_speed(&self, car: usize) -> f64 {
        self.speeds
            .get(car)
            .copied()
            .unwrap_or_else(|| self.speed())
    }

    /// The driven car's speed, which stands for the train's.
    pub fn speed(&self) -> f64 {
        self.speeds
            .get(self.driver)
            .or(self.speeds.first())
            .copied()
            .unwrap_or(0.0)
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
        self.speeds.fill(0.0);
        self.acceleration = 0.0;
    }

    /// The train is on the move already: the speed of each car, forwards along the train.
    pub fn start_moving(&mut self, speeds: impl IntoIterator<Item = f64>) {
        for (own, speed) in self.speeds.iter_mut().zip(speeds) {
            *own = speed;
        }
    }

    /// Total mass with cargo, tonnes.
    pub fn mass(&self) -> f32 {
        self.cars.iter().map(Car::total_mass).sum()
    }

    /// Runs `seconds` in fixed steps and returns how far the front car went, metres, negative
    /// backwards. `slope` is the rise per metre along the track in the direction the first car
    /// faces (positive uphill), the same under every bogie, and is taken as constant over this time.
    pub fn advance(&mut self, seconds: f64, controls: Controls, slope: f32) -> f64 {
        let force = self.uniform_gradient_forces(slope);
        self.run(seconds, controls, &force)
    }

    /// The share of the next step that has passed, 0 to 1.
    pub fn share(&self) -> f64 {
        (self.spare / STEP).clamp(0.0, 1.0)
    }

    /// Seconds of motion run so far, in whole steps: the time between two places of the train.
    /// It stands still through a call too short to make a step.
    pub fn ran(&self) -> f64 {
        self.ran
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
        let force = self.bogie_gradient_forces(slopes);
        self.run(seconds, controls, &force)
    }

    fn run(&mut self, seconds: f64, controls: Controls, gradient: &[f64]) -> f64 {
        self.spare += seconds.max(0.0);
        let mut moved = 0.0;
        while self.spare >= STEP {
            self.spare -= STEP;
            self.ran += STEP;
            moved += self.step(controls, gradient);
        }
        moved
    }

    /// Runs one step with this pull of gravity on each car, kN.
    fn step(&mut self, controls: Controls, gradient: &[f64]) -> f64 {
        let masses: Vec<_> = self
            .cars
            .iter()
            .map(|car| f64::from(car.total_mass()))
            .collect();
        if masses.is_empty() || !masses.iter().all(|&mass| mass > 0.0) {
            return 0.0;
        }
        self.match_cars();
        let mut pushes = self.drive_forces(controls);
        for (push, slope) in pushes.iter_mut().zip(gradient) {
            *push += slope;
        }
        let resistances = self.resistances();
        let brakes = self.brake_forces(controls);
        let brake: f64 = brakes.iter().sum();
        let rolling: f64 = resistances.iter().map(|r| r.0).sum();

        // The brakes give at most the lever's share of full service, and fade out with the
        // speed so that they cannot overshoot a stop (spec: Brake force near a stop).
        let momentum: f64 = masses
            .iter()
            .zip(&self.speeds)
            .map(|(mass, speed)| mass * speed.abs())
            .sum();
        let share = if brake > 0.0 {
            (0.5 * momentum * 60.0 / brake).min(1.0)
        } else {
            0.0
        };
        let bodies: Vec<_> = (0..masses.len())
            .map(|car| {
                let (mass, speed) = (masses[car], self.speeds[car]);
                let (rolling, drag) = resistances[car];
                // Below 0.1 m/s the rolling part fades with the speed (spec: Resistance, rule 3).
                let fade = (speed.abs() * 10.0).min(1.0);
                let friction = drag * speed * speed + rolling * fade + brakes[car] * share;
                Body {
                    mass,
                    free: speed + pushes[car] / mass * STEP,
                    friction: friction * STEP,
                }
            })
            .collect();
        let links: Vec<_> = self
            .couplers
            .iter()
            .zip(&self.gaps)
            .map(|(coupler, &gap)| coupler.link(gap))
            .collect();
        let mut next = solve(&bodies, &links);

        // Friction cannot reverse the train, and holds one that nothing pushes hard enough. That
        // goes for the train as a whole, so that slack left in the couplers does not make it creep.
        let holds = pushes.iter().sum::<f64>().abs() <= rolling + brake;
        let resting = self.speeds.iter().all(|speed| speed.abs() < RESTING_SPEED);
        let crossed = self
            .speeds
            .iter()
            .zip(&next)
            .all(|(speed, next)| *speed != 0.0 && next.signum() != speed.signum());
        if (crossed || resting) && holds {
            next.fill(0.0);
        }

        for (index, (gap, coupler)) in self.gaps.iter_mut().zip(&self.couplers).enumerate() {
            *gap = coupler.limit(*gap + (next[index] - next[index + 1]) * STEP);
        }
        let front = (self.speeds[0] + next[0]) / 2.0 * STEP;
        let before = self.speed();
        self.speeds = next;
        self.acceleration = (self.speed() - before) / STEP;
        front
    }

    /// Gives every car a speed and all but the last a coupler, after `cars` has changed.
    fn match_cars(&mut self) {
        let count = self.cars.len();
        self.speeds.resize(count, self.speed());
        self.couplers.resize(count - 1, Coupler::RIGID);
        self.gaps.resize(count - 1, 0.0);
    }
}

#[cfg(test)]
mod tests;

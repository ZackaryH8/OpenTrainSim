//! A vehicle's brake equipment as the consist drives it: air, vacuum or both, the hand brake
//! and, on a vehicle with a brake valve, the handle valve and its main reservoir.
//!
//! Spec: `tsc-spec/specs/brakes.md`.

use controls::BrakeLever;
use saves::Archive;

use crate::{AirBrake, AirBrakeData, BrakeRates, HandleValve, VacuumBrake, VacuumData};

/// Pounds force to kilonewtons (the factor the game applies to the hand brake's `MaxForce`).
pub const KILONEWTONS_PER_POUND_FORCE: f32 = 4.448_222 * 0.001;

/// Bar per psi: the cab gauges show bar, the blueprints and the brake maths use psi.
pub const BAR_PER_PSI: f32 = 1.0 / 14.503_774;

/// Psi per inch of mercury: the game turns a vacuum brake's blueprint pressures into psi.
pub const PSI_PER_INCH: f32 = 0.491_154_1;

/// The main reservoir and its compressor (`cBrakeAirSystemBlueprint`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AirSystem {
    /// `ReservoirVolume`; air is drawn from 1728 times this.
    pub volume: f32,
    /// The compressor starts below this, psi.
    pub restart_pressure: f32,
    /// ... and stops above this, psi.
    pub cut_out_pressure: f32,
    /// The compressor's `PowerRating`; over the volume, psi per second while it runs.
    pub compressor_rate: f32,
}

/// Air drawn from the reservoir per psi the driver's valve adds to the pipe, in volume units
/// (`k` of `cBrakePowerSource::drawAir`, 0x180c4b4f0): 500 over the reservoir's 1728 · volume
/// fits the capture of 2026-12-20 (0.2894 psi lost per psi released).
pub const DRAW_PER_PSI: f32 = 500.0;

/// The driver's valve of one brake assembly, and on the train brake the main reservoir.
#[derive(Debug, Clone, PartialEq)]
pub struct Valve {
    pub handle: HandleValve,
    pub rates: BrakeRates,
    /// Main reservoir pressure, psi: the most an air valve can feed the pipe.
    pub reservoir: f32,
    /// Without one the reservoir never changes.
    pub system: Option<AirSystem>,
    pub compressor_on: bool,
}

impl Valve {
    /// Takes the air for a pipe rise of `risen` psi out of the reservoir.
    pub fn draw(&mut self, risen: f32) {
        let Some(system) = self.system else { return };
        let volume = system.volume * 1728.0;
        if volume > 0.0 && risen > 0.0 {
            let held = volume * self.reservoir;
            self.reservoir = (held - (risen * DRAW_PER_PSI).min(held)) / volume;
        }
    }

    /// The compressor runs from below its restart pressure until the cut-out pressure
    /// (`cModernCompressorEjector`, 0x180c4d120).
    pub fn run_compressor(&mut self, dt: f32) {
        let Some(system) = self.system else { return };
        if self.reservoir >= system.cut_out_pressure {
            self.compressor_on = false;
        } else if self.reservoir < system.restart_pressure {
            self.compressor_on = true;
        }
        if self.compressor_on && system.volume > 0.0 {
            self.reservoir += system.compressor_rate * dt / system.volume;
        }
    }
}

/// The pressures a vehicle hands to the next one along the train.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Pipes {
    /// `TrainAirPipePressure`.
    pub air: f32,
    /// `MainResAirPipePressure`.
    pub main: f32,
    /// The vacuum train pipe, psi of vacuum.
    pub vacuum: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AirUnit {
    pub data: AirBrakeData,
    pub state: AirBrake,
}

#[derive(Debug, Clone, PartialEq)]
pub struct VacuumUnit {
    pub data: VacuumData,
    pub state: VacuumBrake,
}

/// One brake assembly of a vehicle (its train brake or its loco brake).
#[derive(Debug, Clone, PartialEq)]
pub struct BrakeGear {
    /// Both on a dual brake (`cEngineSimDualBraking`).
    pub air: Option<AirUnit>,
    pub vacuum: Option<VacuumUnit>,
    /// Which half of a dual brake works: air, unless the train has a vacuum-only vehicle.
    pub use_air: bool,
    pub pipes: Pipes,
    /// kN of brake force per tonne of vehicle at full cylinder force:
    /// `MaxForcePercentOfVehicleWeight` over 100.
    pub force_per_tonne: f32,
    /// `Handbrake` `MaxForce`, pounds force; of the air half on a dual brake.
    pub hand_brake_force: f32,
    /// The same of a dual brake's vacuum half.
    pub vacuum_hand_brake_force: f32,
    /// A dual brake's vacuum half has a `Control` of its own.
    pub vacuum_has_control: bool,
    /// `HandBrake`, 0 to 1.
    pub hand_brake: f32,
    /// `BrakeFade` and `BrakeLock` (failure values a script can set).
    pub fade: f32,
    pub lock: f32,
    /// A `LocoBrakeAssembly`.
    pub is_loco: bool,
    /// `ProportionalBrake`: on a loco brake, the train brake's pipe drop applies it too.
    pub proportional: bool,
    /// Present on a vehicle with a driver's brake valve.
    pub valve: Option<Valve>,
    /// The control that moves the valve (`CabControlName`), if the blueprint names one.
    pub control: Option<String>,
}

impl BrakeGear {
    pub(crate) fn keep(&mut self, archive: &mut Archive) {
        let air = self.air.iter_mut();
        archive.each("air", air, |archive, unit| unit.state.keep(archive));
        let vacuum = self.vacuum.iter_mut();
        archive.each("vacuum", vacuum, |archive, unit| unit.state.keep(archive));
        archive.value("use-air", &mut self.use_air);
        archive.value("air-pipe", &mut self.pipes.air);
        archive.value("main-pipe", &mut self.pipes.main);
        archive.value("vacuum-pipe", &mut self.pipes.vacuum);
        archive.value("hand-brake", &mut self.hand_brake);
        archive.value("fade", &mut self.fade);
        archive.value("lock", &mut self.lock);
        archive.each("valve", self.valve.iter_mut(), |archive, valve| {
            valve.handle.keep(archive);
            archive.value("reservoir", &mut valve.reservoir);
            archive.value("compressor", &mut valve.compressor_on);
        });
    }

    pub fn new(data: AirBrakeData, force_per_tonne: f32) -> Self {
        let state = AirBrake::new(&data);
        let mut gear = Self::empty(force_per_tonne);
        gear.pipes.air = data.max_system_pressure;
        gear.pipes.main = data.max_system_pressure;
        gear.air = Some(AirUnit { data, state });
        gear
    }

    pub fn new_vacuum(data: VacuumData, force_per_tonne: f32) -> Self {
        let mut gear = Self::empty(force_per_tonne);
        gear.pipes.vacuum = data.max_system_pressure;
        gear.add_vacuum(data);
        gear
    }

    /// Makes an air brake a dual one.
    pub fn add_vacuum(&mut self, data: VacuumData) {
        if self.air.is_some() {
            self.pipes.vacuum = data.max_system_pressure;
        }
        self.vacuum = Some(VacuumUnit {
            data,
            state: VacuumBrake::new(&data),
        });
    }

    fn empty(force_per_tonne: f32) -> Self {
        Self {
            air: None,
            vacuum: None,
            use_air: true,
            pipes: Pipes::default(),
            force_per_tonne,
            hand_brake_force: 0.0,
            vacuum_hand_brake_force: 0.0,
            vacuum_has_control: false,
            hand_brake: 0.0,
            fade: 0.0,
            lock: 0.0,
            is_loco: false,
            proportional: false,
            valve: None,
            control: None,
        }
    }

    /// Adds a driver's valve, charged to the pipe it works.
    pub fn with_valve(
        mut self,
        handle: HandleValve,
        reservoir: f32,
        system: Option<AirSystem>,
    ) -> Self {
        let rates = match (&self.air, &self.vacuum) {
            (Some(air), _) => BrakeRates {
                release: air.data.max_release_rate,
                application: air.data.max_application_rate,
                min_system_pressure: air.data.min_system_pressure,
            },
            (None, Some(vacuum)) => BrakeRates {
                // Unlike the chamber, the valve reads these in psi (blueprint getters +80, +88).
                release: vacuum.data.max_release_rate * PSI_PER_INCH,
                application: vacuum.data.max_application_rate * PSI_PER_INCH,
                min_system_pressure: vacuum.data.min_system_pressure,
            },
            (None, None) => return self,
        };
        self.valve = Some(Valve {
            handle,
            rates,
            reservoir,
            system,
            compressor_on: false,
        });
        self
    }

    pub fn is_dual(&self) -> bool {
        self.air.is_some() && self.vacuum.is_some()
    }

    /// A brake that only works from a vacuum pipe.
    pub fn is_vacuum_only(&self) -> bool {
        self.air.is_none() && self.vacuum.is_some()
    }

    /// The air half is the one working.
    fn on_air(&self) -> bool {
        self.air.is_some() && (self.vacuum.is_none() || self.use_air)
    }

    /// `CylinderPressure`: the air cylinder, or the vacuum chamber.
    pub fn cylinder(&self) -> f32 {
        match (&self.air, &self.vacuum) {
            (Some(air), _) if self.on_air() => air.state.cylinder,
            (_, Some(vacuum)) => vacuum.state.chamber,
            _ => 0.0,
        }
    }

    pub fn max_cylinder(&self) -> f32 {
        match (&self.air, &self.vacuum) {
            (Some(air), _) if self.on_air() => air.data.max_cylinder_pressure,
            (_, Some(vacuum)) => vacuum.data.max_cylinder_pressure,
            _ => 0.0,
        }
    }

    /// Puts the working cylinder (or chamber) at `pressure`, as the loco brake is set.
    pub fn set_cylinder(&mut self, pressure: f32) {
        let on_air = self.on_air();
        match (&mut self.air, &mut self.vacuum) {
            (Some(air), _) if on_air => air.state.cylinder = pressure,
            (_, Some(vacuum)) => vacuum.state.chamber = pressure,
            _ => {}
        }
    }

    /// How far the brake is applied, 0 to 1 (IDA 0x180bea690): of the pressure for full force, so
    /// [`Self::set_fraction`] on the next vehicle gives back another cylinder pressure where that
    /// is not `MaxCylinderPressure`.
    pub fn fraction(&self) -> f32 {
        match (&self.air, &self.vacuum) {
            (Some(air), _) if self.on_air() => air.state.fraction(&air.data),
            (_, Some(vacuum)) => vacuum.state.fraction(&vacuum.data),
            _ => 0.0,
        }
    }

    /// Takes over the application of the vehicle ahead (vtable +0x80). A dual brake does not:
    /// the game's sets only the outer object, not either half.
    pub fn set_fraction(&mut self, fraction: f32) {
        if self.is_dual() {
            return;
        }
        if let Some(air) = &mut self.air {
            air.state.cylinder = air.data.max_cylinder_pressure * fraction;
        }
        if let Some(vacuum) = &mut self.vacuum {
            vacuum.state.set_fraction(&vacuum.data, fraction);
        }
    }

    /// Empties the pipes and puts the brake fully on, both halves of a dual one.
    pub fn apply_fully(&mut self) {
        self.pipes = Pipes::default();
        if let Some(air) = &mut self.air {
            air.state.pipe = 0.0;
            air.state.cylinder = air.data.max_cylinder_pressure;
        }
        if let Some(vacuum) = &mut self.vacuum {
            vacuum.state.pipe = 0.0;
            vacuum.state.set_fraction(&vacuum.data, 1.0);
        }
    }

    /// Runs the air or vacuum equipment for `dt` seconds and returns the force the vehicle's
    /// brake gives, kN.
    pub fn step(&mut self, dt: f32, mass: f32) -> f32 {
        let full = self.force_per_tonne * mass;
        let dual = self.is_dual();
        if let Some(air) = &mut self.air {
            air.state.pipe = self.pipes.air;
            air.state.main_pipe = self.pipes.main;
            air.state.step(dt, &air.data, full);
            if !dual {
                self.pipes.air = air.state.pipe;
                self.pipes.main = air.state.main_pipe;
            }
        }
        if let Some(vacuum) = &mut self.vacuum {
            vacuum.state.pipe = match &self.air {
                // A dual brake's vacuum half follows its air half, except on vacuum without a
                // control of its own (IDA 0x180bfa880).
                Some(air) if self.use_air || self.vacuum_has_control => {
                    vacuum.data.max_system_pressure * (1.0 - air.state.fraction(&air.data))
                }
                _ => self.pipes.vacuum,
            };
            vacuum.state.step(dt, &vacuum.data);
            if !dual {
                self.pipes.vacuum = vacuum.state.pipe;
            }
        }
        self.force(mass)
    }

    /// The force from the pressures as they are, kN (`cEngineSimBraking::calcBrakeForce`,
    /// 0x180bea860): the larger of the cylinder and the hand brake, both reduced by fade, or the
    /// lock if that is more.
    pub fn force(&self, mass: f32) -> f32 {
        let full = self.force_per_tonne * mass;
        let cylinder = match (&self.air, &self.vacuum) {
            (Some(air), _) if self.on_air() => {
                let top = air.data.pressure_for_max_force;
                if top > 0.0 {
                    full * (air.state.cylinder / top).min(1.0)
                } else {
                    0.0
                }
            }
            (_, Some(vacuum)) => full * vacuum.state.fraction(&vacuum.data),
            _ => 0.0,
        };
        let hand_force = if self.is_dual() && !self.use_air {
            self.vacuum_hand_brake_force
        } else {
            self.hand_brake_force
        };
        let hand = KILONEWTONS_PER_POUND_FORCE * hand_force * self.hand_brake;
        (cylinder.max(hand) * (1.0 - self.fade)).max(full * self.lock)
    }

    /// One step of the driver's valve with the handle at `lever`: the new pipe pressure goes
    /// into the pipe it works, and the air it added comes out of `supply`, the train brake's
    /// valve. `None` when this is that valve: a loco brake's leaves the loco brake's own pipe
    /// alone and sets its cylinder instead ([`Self::follow_train_brake`]).
    pub fn work_valve(&mut self, dt: f32, lever: BrakeLever, supply: Option<&mut Valve>) {
        // A dual brake's valve is the air one, whichever half is braking.
        let on_air = self.air.is_some();
        let is_train = !self.is_loco;
        let Some(valve) = &mut self.valve else { return };
        let before = valve.handle.pressure;
        // Only an air valve is limited by the reservoir (IDA 0x180bf86d0, blueprint test).
        let limit = match (&supply, on_air) {
            (_, false) => f32::INFINITY,
            (Some(supply), true) => supply.reservoir,
            (None, true) => valve.reservoir,
        };
        let pipe = valve.handle.step(dt, limit, lever, &valve.rates);
        if on_air {
            match supply {
                Some(supply) => supply.draw(pipe - before),
                None => valve.draw(pipe - before),
            }
        }
        if is_train && on_air {
            self.pipes.air = pipe;
        } else if is_train {
            self.pipes.vacuum = pipe;
        }
    }

    /// How far the valve has dropped its pipe, 0 to 1 (vtable +0x130).
    pub fn pipe_drop(&self) -> f32 {
        self.valve.as_ref().map_or(0.0, |valve| {
            let max = valve.handle.max_usable;
            if max > 0.0 {
                ((max - valve.handle.pressure) / max).clamp(0.0, 1.0)
            } else {
                0.0
            }
        })
    }

    /// Sets this loco brake's cylinder from its own valve and the train brake of the same
    /// vehicle: the larger of the two, never the sum (`updateBrakeAssemblies`, 0x180bec090).
    /// Without a valve of its own it is left alone.
    pub fn follow_train_brake(&mut self, train: &BrakeGear, reservoir: f32) {
        let Some(valve) = &self.valve else { return };
        let (usable, pipe) = (valve.handle.max_usable, valve.handle.pressure);
        let dropped = usable - pipe;
        let own = if train.valve.is_some() {
            let proportional = if self.proportional {
                (self.max_cylinder() * train.pipe_drop()).min(reservoir)
            } else {
                0.0
            };
            proportional.max(dropped)
        } else if self.is_vacuum_only() {
            pipe
        } else {
            dropped
        };
        // A dual brake on vacuum has no cylinder pressure an air loco brake could copy: the
        // game takes the loco's own, scaled from the train valve's pressure to the loco valve's.
        let from_train = match &train.valve {
            _ if !train.is_dual() || train.use_air || self.air.is_none() => train.cylinder(),
            Some(valve) if valve.handle.max_usable > 0.0 => own / valve.handle.max_usable * usable,
            _ => own,
        };
        self.set_cylinder(own.max(from_train));
    }
}

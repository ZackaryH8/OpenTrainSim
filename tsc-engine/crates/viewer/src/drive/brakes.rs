//! The brake system of the driven train: gauges, AWS, the brake controls and failures, and the data fitted to each car.

use super::*;

impl Aws {
    /// One frame: a reset ends it; else the time runs down and, out, the brake stays on.
    pub(super) fn step(self, seconds: f32, reset: bool) -> Self {
        match self {
            Self::Idle => Self::Idle,
            _ if reset => Self::Idle,
            Self::Warning(left) if left - seconds > 0.0 => Self::Warning(left - seconds),
            Self::Warning(_) | Self::Braking => Self::Braking,
        }
    }
}

impl Drive {
    /// Writes the brake gauges into the driven vehicle's controls, where the cab scripts read
    /// them. The game fills in one vehicle's only (capture of 2026-12-20).
    pub(super) fn show_brake_gauges(&mut self) {
        let driver = self.driver;
        let consist = &self.consist;
        let pipes = consist.pipes(driver);
        let gear = consist.cars.get(driver).and_then(|c| c.brake_gear.as_ref());
        let vacuum = gear.is_some_and(|gear| gear.air.is_none() || !gear.use_air);
        let air_gauges = [
            ("BrakePipePressure", pipes.air),
            ("AirBrakePipePressure", pipes.air),
            ("EqReservoirPressure", pipes.air),
            ("MainReservoirPressure", consist.reservoir()),
            ("LocoBrakeCylinderPressure", consist.loco_cylinder(driver)),
        ];
        let cylinder = consist.cylinder(driver);
        let vacuum_pipe = gear
            .and_then(|gear| gear.vacuum.as_ref())
            .map(|unit| unit.state.pipe);
        let mut object = self.vehicle.borrow_mut();
        let controls = &mut object.controls;
        for (name, psi) in air_gauges {
            apply_pressure(controls, name, psi);
        }
        apply_pressure(controls, "TrainBrakeCylinderPressure", cylinder);
        if let Some(pipe) = vacuum_pipe {
            apply_pressure(controls, "VacuumBrakePipePressure", pipe);
        }
        if vacuum {
            apply_pressure(controls, "VacuumBrakeChamberPressure", cylinder);
        }
    }

    /// The AWS timer (`cEngine::UpdateAWSTimer`): the driver's `AWSReset` clears the warning,
    /// otherwise when `AWS_TIME` has run out the `EmergencyBrake` is held on until it does.
    pub(super) fn update_aws(&mut self, seconds: f64) {
        // `CheckOverspeed` of an engine simulation's script brakes as the safety systems do.
        if std::mem::take(&mut self.vehicle.borrow_mut().stopped_for_speed) {
            self.conduct.cause = Cause::Safety;
        }
        if self.aws == Aws::Idle {
            return;
        }
        let reset = self.controls().value("AWSReset").is_some_and(|v| v > 0.0);
        self.aws = self.aws.step(seconds as f32, reset);
        if self.aws == Aws::Braking {
            self.conduct.cause = Cause::Safety;
        }
        let mut controls = self.controls_mut();
        match self.aws {
            Aws::Idle if reset => {
                for name in ["AWS", "AWSReset", "AWSWarnCount"] {
                    controls.set_value(name, 0.0);
                }
            }
            Aws::Braking => controls.set_value("EmergencyBrake", 1.0),
            _ => {}
        }
    }

    /// What the engine does with the brake controls before they are read: the `EmergencyBrake`
    /// and `EmergencyStopReset` buttons, and power cancelling the dynamic brake while the loco
    /// brake is on (IDA 0x180bfcda0, 0x180bff7b0). A brake without a valve has no control to move
    /// or read here.
    pub(super) fn work_brake_controls(&mut self) {
        let car = self.consist.cars.get(self.driver);
        let train_brake = car.and_then(|car| match &car.brake_gear {
            Some(gear) => gear.control.as_deref(),
            // A kind of brake that is not read: the stand-in works on the usual lever.
            None => Some(physics::TRAIN_BRAKE_CONTROL),
        });
        let loco_brake = car
            .and_then(|car| car.loco_gear.as_ref())
            .and_then(|gear| gear.control.as_deref());
        let mut object = self.vehicle.borrow_mut();
        let controls = &mut object.controls;
        if controls.value("EmergencyBrake").is_some_and(|v| v > 0.0)
            && let Some(train_brake) = train_brake
        {
            brake_hardest(controls, train_brake);
        }
        if controls
            .value("EmergencyStopReset")
            .is_some_and(|v| v > 0.0)
        {
            controls.set_value("EmergencyStopReset", 0.0);
            reset_after_stop(controls, train_brake);
        }
        let throttle = controls.throttle_fraction();
        let loco_brake = loco_brake
            .and_then(|name| controls.value(name))
            .unwrap_or(0.0);
        let diesel = self
            .consist
            .cars
            .get(self.driver)
            .is_some_and(|car| matches!(car.engine, Some(Engine::Diesel(_))));
        if diesel && loco_brake > 0.0 && (throttle != self.last_throttle || throttle > 0.0) {
            controls.set_value("DynamicBrake", 0.0);
        }
        self.last_throttle = throttle;
    }

    /// Passes each vehicle's own `HandBrake` to its brakes. One without the control keeps its
    /// setting (IDA 0x180bea860).
    pub(super) fn apply_hand_brakes(&mut self) {
        for (index, unit) in self.fleet.iter().enumerate() {
            if let Some(setting) = unit.object.borrow().controls.value("HandBrake") {
                self.consist.set_hand_brake(index, setting);
            }
        }
    }

    /// Passes the failure values a script set with `SetBrakeFailureValue` to the train brakes.
    pub(super) fn apply_brake_failures(&mut self) {
        for (index, unit) in self.fleet.iter().enumerate() {
            let object = unit.object.borrow();
            let value = |name: &str| {
                object
                    .failures
                    .iter()
                    .find(|(key, _)| key.eq_ignore_ascii_case(name))
                    .map_or(0.0, |(_, value)| *value)
            };
            self.consist
                .set_brake_failure(index, value("BRAKE_FADE"), value("BRAKE_LOCK"));
        }
    }

    /// Copies each control marked `ApplyToConsist` on the driven vehicle to the other vehicles
    /// that have it, every frame (`cConsist` `SetFromJumperCable`): the value, clamped to the
    /// receiver's range. Targets are left alone, no `OnControlValueChange` is raised and nothing
    /// is negated, not even `Reverser` (spec: consist.md). The trailing cars of a multiple unit
    /// work their engines, and so their sounds, from these.
    pub(super) fn apply_to_consist(&mut self) {
        let driven = self.vehicle.borrow();
        let controls = &driven.controls;
        for name in controls.names() {
            if !controls.setting(name).is_some_and(|s| s.apply_to_consist) {
                continue;
            }
            let value = controls.value(name).unwrap_or(0.0);
            for (index, unit) in self.fleet.iter().enumerate() {
                if index == self.driver {
                    continue;
                }
                unit.object.borrow_mut().controls.apply(name, value);
            }
        }
    }
}

/// Moves the control of the train brake to its emergency notch, and the combined lever to its
/// notch of the same name, if it has one (IDA 0x180bf8530).
pub(super) fn brake_hardest(controls: &mut ControlSet, train_brake: &str) {
    let notch = controls
        .setting(train_brake)
        .and_then(|setting| {
            let mut notches = EMERGENCY_NOTCHES.into_iter();
            notches.find(|notch| setting.notch_value(notch, 1.0).is_some())
        })
        .unwrap_or(EMERGENCY_NOTCHES[0]);
    for name in [train_brake, "CombinedThrottleBrake"] {
        let target = controls
            .setting(name)
            .and_then(|setting| setting.notch_value(notch, 1.0));
        if let Some(target) = target {
            controls.set_value(name, target);
        }
    }
}

/// What `EmergencyStopReset` does: no power, then the control of the train brake to 0, also on a
/// vehicle with a combined lever, which only moves if there is a brake valve.
pub(super) fn reset_after_stop(controls: &mut ControlSet, train_brake: Option<&str>) {
    if !controls.exists("CombinedThrottleBrake") {
        controls.set_value("Regulator", 0.0);
    } else if train_brake.is_some() {
        controls.set_combined_throttle(0.0);
    }
    if let Some(train_brake) = train_brake {
        controls.set_value(train_brake, 0.0);
    }
}

/// The data of an air brake from its blueprint.
pub(super) fn air_data(blueprint: &world::AirBrakeBlueprint) -> physics::AirBrakeData {
    use physics::{AirBrakeData, Auxiliary, Distributor, Emergency};
    AirBrakeData {
        equipment_type: blueprint.equipment_type,
        graduated_release: blueprint.graduated_release,
        max_release_rate: blueprint.max_release_rate,
        max_application_rate: blueprint.max_application_rate,
        max_cylinder_pressure: blueprint.max_cylinder_pressure,
        pressure_for_max_force: blueprint.pressure_for_max_force,
        max_system_pressure: blueprint.max_system_pressure,
        min_system_pressure: blueprint.min_system_pressure,
        triple_valve_ratio: blueprint.triple_valve_ratio,
        retainer_type: blueprint.retainer_type,
        retainer_slow_release_rate: blueprint.retainer_slow_release_rate,
        pressure_gain: blueprint.pressure_gained_from_one_pipe_pounds,
        auxiliary: blueprint
            .auxiliary
            .map(|(max_charging_rate, max_reservoir_pressure)| Auxiliary {
                max_charging_rate,
                max_reservoir_pressure,
            }),
        emergency: blueprint
            .emergency
            .map(|(reservoir_pressure, charge_rate)| Emergency {
                reservoir_pressure,
                charge_rate,
            }),
        distributor: blueprint.distributor.map(|d| Distributor {
            normal_full_release_pressure: d.normal_full_release_pressure,
            train_pipe_control_ratio: d.train_pipe_control_ratio,
            max_emergency_res_pressure: d.max_emergency_res_pressure,
            emergency_application_pressure: d.emergency_application_pressure,
        }),
    }
}

/// The data of a vacuum brake: its pressures go from inches of mercury to psi, its rates do not.
pub(super) fn vacuum_data(blueprint: &world::AirBrakeBlueprint) -> physics::VacuumData {
    use physics::PSI_PER_INCH;
    physics::VacuumData {
        max_release_rate: blueprint.max_release_rate,
        max_application_rate: blueprint.max_application_rate,
        max_cylinder_pressure: blueprint.max_cylinder_pressure * PSI_PER_INCH,
        pressure_for_max_force: blueprint.pressure_for_max_force * PSI_PER_INCH,
        max_system_pressure: blueprint.max_system_pressure * PSI_PER_INCH,
        min_system_pressure: blueprint.min_system_pressure * PSI_PER_INCH,
    }
}

/// One brake assembly from its air data, vacuum data or (a dual brake) both. With `valves`, one
/// with a brake control gets a driver's valve: the air one of a dual brake.
pub(super) fn brake_gear(
    air: Option<&world::AirBrakeBlueprint>,
    vacuum: Option<&world::AirBrakeBlueprint>,
    air_system: Option<&world::AirSystemBlueprint>,
    valves: bool,
) -> Option<physics::BrakeGear> {
    use physics::{BrakeGear, ControlData, HandleValve};
    let first = air.or(vacuum)?;
    let per_tonne = first.max_force_percent / 100.0;
    let mut gear = match (air, vacuum) {
        (Some(air), vacuum) => {
            let mut gear = BrakeGear::new(air_data(air), per_tonne);
            if let Some(vacuum) = vacuum {
                gear.add_vacuum(vacuum_data(vacuum));
            }
            gear
        }
        (None, _) => BrakeGear::new_vacuum(vacuum_data(first), per_tonne),
    };
    gear.hand_brake_force = first.hand_brake_force;
    gear.vacuum_hand_brake_force = vacuum.map_or(0.0, |v| v.hand_brake_force);
    gear.vacuum_has_control = vacuum.is_some_and(|v| v.control.is_some());
    gear.proportional = first.proportional;
    if let Some(control) = first.control.as_ref().filter(|_| valves) {
        // The control's own pressures and rates are psi on a vacuum brake too.
        let system_pressure = if air.is_some() {
            first.max_system_pressure
        } else {
            first.max_system_pressure * physics::PSI_PER_INCH
        };
        let handle = HandleValve::new(
            system_pressure,
            ControlData {
                max_quick_release_rate: control.max_quick_release_rate,
                emergency_application_rate: control.emergency_application_rate,
                minimum_reduction: control.minimum_reduction_pressure,
                full_service_drop: control.full_service_pressure_drop,
                max_drop_normal: control.max_pressure_drop_in_normal_application,
                min_continuous_release_rate: control.min_continuous_service_release_rate,
            },
        );
        let reservoir = air_system.map_or(system_pressure, |air| air.main_res_max_air_pressure);
        let system = air_system.map(|air| physics::AirSystem {
            volume: air.reservoir_volume,
            restart_pressure: air.restart_pressure,
            cut_out_pressure: air.cut_out_pressure,
            compressor_rate: air.compressor_power_rating,
        });
        gear = gear.with_valve(handle, reservoir, system);
        gear.control = Some(control.cab_control.clone());
    }
    Some(gear)
}

/// Gives a car its train and loco brakes. `valves` is for a vehicle with an engine simulation:
/// only those have their brake valves worked.
pub(super) fn fit_brakes(
    car: &mut Car,
    brakes: &world::BrakeBlueprints,
    air_system: Option<&world::AirSystemBlueprint>,
    valves: bool,
) {
    car.brake_gear = brake_gear(
        brakes.air.as_ref(),
        brakes.vacuum.as_ref(),
        air_system,
        valves,
    );
    let loco = brakes.loco.as_ref();
    let is_vacuum = loco.is_some_and(|l| l.is_vacuum);
    car.loco_gear = brake_gear(
        loco.filter(|_| !is_vacuum),
        loco.filter(|_| is_vacuum),
        None,
        valves,
    );
    if let Some(gear) = &mut car.loco_gear {
        gear.is_loco = true;
    }
}

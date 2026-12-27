//! A vehicle's air brake: triple valve or distributor, reservoirs, cylinder and the force it makes.
//!
//! Spec: `tsc-spec/specs/brakes.md`, "Air brake per-step update" (`cEngineSimAirBrake`, IDA
//! 0x180bf7380 and the steps it calls). Pressures are in the game's units (psi for the cylinder
//! limits of the retainers), rates per second.
//!
//! The pipe pressure is the vehicle's own copy (`TrainAirPipePressure`): the caller sets `pipe`
//! and `main_pipe` from the vehicle ahead.

use saves::Archive;

/// `AuxiliaryBraking`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Auxiliary {
    pub max_charging_rate: f32,
    pub max_reservoir_pressure: f32,
}

/// `EmergencyBraking`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Emergency {
    pub reservoir_pressure: f32,
    pub charge_rate: f32,
}

/// The distributor (`Distributor` in the blueprint).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Distributor {
    pub normal_full_release_pressure: f32,
    pub train_pipe_control_ratio: f32,
    pub max_emergency_res_pressure: f32,
    /// `EmergencyApplicationPressure` (blueprint +0x14): the most cylinder pressure it asks for.
    pub emergency_application_pressure: f32,
}

/// What the air brake takes from its blueprint (`cTrainAirBrakeDataBlueprint`).
#[derive(Debug, Clone, PartialEq)]
pub struct AirBrakeData {
    /// `EquipmentType`, the number the game uses.
    pub equipment_type: u32,
    pub graduated_release: bool,
    pub max_release_rate: f32,
    pub max_application_rate: f32,
    pub max_cylinder_pressure: f32,
    pub pressure_for_max_force: f32,
    pub max_system_pressure: f32,
    pub min_system_pressure: f32,
    pub triple_valve_ratio: f32,
    /// `RetainerType`: 0 none.
    pub retainer_type: u32,
    pub retainer_slow_release_rate: f32,
    /// `PressureGainedFromOnePipePounds`.
    pub pressure_gain: f32,
    pub auxiliary: Option<Auxiliary>,
    pub emergency: Option<Emergency>,
    pub distributor: Option<Distributor>,
}

/// The state of one air brake.
#[derive(Debug, Clone, PartialEq)]
pub struct AirBrake {
    pub cylinder: f32,
    pub force: f32,
    /// `TargetCylinderPressure`: a floor the cylinder is held at (set from outside).
    pub target_cylinder: f32,
    pub emergency_reservoir: f32,
    /// `TrainAirPipePressure`.
    pub pipe: f32,
    /// 1 while the brake releases, 2 while it applies.
    pub pipe_trend: u8,
    /// `MainResAirPipePressure`.
    pub main_pipe: f32,
    pub max_usable: f32,
    /// `RetainingBrakeState`.
    pub retainer_state: u32,
    pub aux_reservoir: f32,
    pub max_aux_reservoir: f32,
    emergency_charge_rate: f32,
    aux_charge_rate: f32,
}

impl AirBrake {
    pub(crate) fn keep(&mut self, archive: &mut Archive) {
        archive.value("cylinder", &mut self.cylinder);
        archive.value("force", &mut self.force);
        archive.value("target-cylinder", &mut self.target_cylinder);
        archive.value("emergency-reservoir", &mut self.emergency_reservoir);
        archive.value("pipe", &mut self.pipe);
        archive.value("pipe-trend", &mut self.pipe_trend);
        archive.value("main-pipe", &mut self.main_pipe);
        archive.value("max-usable", &mut self.max_usable);
        archive.value("retainer", &mut self.retainer_state);
        archive.value("aux-reservoir", &mut self.aux_reservoir);
        archive.value("max-aux-reservoir", &mut self.max_aux_reservoir);
        archive.value("emergency-charge-rate", &mut self.emergency_charge_rate);
        archive.value("aux-charge-rate", &mut self.aux_charge_rate);
    }

    /// A brake charged to the system pressure with an empty cylinder (0x180bf7270).
    pub fn new(data: &AirBrakeData) -> Self {
        let system = data.max_system_pressure;
        Self {
            cylinder: 0.0,
            force: 0.0,
            target_cylinder: 0.0,
            emergency_reservoir: data.emergency.map_or(0.0, |e| e.reservoir_pressure),
            pipe: system,
            pipe_trend: 0,
            main_pipe: system,
            max_usable: system,
            retainer_state: 0,
            aux_reservoir: system,
            max_aux_reservoir: data.auxiliary.map_or(system, |a| a.max_reservoir_pressure),
            emergency_charge_rate: data.emergency.map_or(0.0, |e| e.charge_rate),
            aux_charge_rate: data
                .auxiliary
                .map_or(data.max_release_rate, |a| a.max_charging_rate),
        }
    }

    /// One step of `dt` seconds. `max_force` is the force at full cylinder pressure. Returns the
    /// force.
    pub fn step(&mut self, dt: f32, data: &AirBrakeData, max_force: f32) -> f32 {
        self.charge_aux(dt, data);
        // The emergency reservoir step (0x180bf7e20) compares the pressure with itself, so in the
        // game it never changes anything.
        match data.distributor {
            Some(distributor) => self.with_distributor(dt, data, &distributor, max_force),
            None => self.without_distributor(dt, data, max_force),
        }
        if data.retainer_type != 0 {
            self.retainers(dt, data);
        }
        self.force
    }

    /// 0x180bf7c20: for equipment type 3 the aux reservoir fills from the main-reservoir pipe, for
    /// type 2 from the train pipe.
    fn charge_aux(&mut self, dt: f32, data: &AirBrakeData) {
        let gain = data.pressure_gain;
        let aux = self.aux_reservoir;
        match data.equipment_type {
            3 if self.main_pipe > aux && self.max_aux_reservoir > aux => {
                let rate = data.auxiliary.map_or(0.0, |a| a.max_charging_rate);
                let move_ = (self.main_pipe - aux).min(dt * rate);
                let mut moved = move_ / (gain + 2.0);
                if self.max_aux_reservoir > 0.0 {
                    let room = (self.max_aux_reservoir.min(self.max_usable) - aux) / gain;
                    moved = 0.0f32.max(room.min(moved));
                }
                self.main_pipe -= moved.min(self.main_pipe);
                self.aux_reservoir += gain * moved;
            }
            2 if self.pipe > aux => {
                let move_ = (dt * self.aux_charge_rate).min((self.pipe - aux) * 0.5);
                let mut moved = move_ / (gain + 2.0);
                if self.max_aux_reservoir > 0.0 {
                    moved = ((self.max_aux_reservoir - aux) / gain).min(moved);
                }
                self.pipe -= moved.min(self.pipe);
                self.aux_reservoir += gain * moved;
            }
            _ => {}
        }
    }

    /// How far the brake is applied, 0 to 1: the cylinder over `PressureForMaxForce`.
    pub fn fraction(&self, data: &AirBrakeData) -> f32 {
        let full = data.pressure_for_max_force;
        if self.cylinder > full {
            1.0
        } else if full > 0.0 {
            (self.cylinder / full).max(0.0)
        } else {
            0.0
        }
    }

    /// The force from the cylinder pressure.
    fn update_force(&mut self, data: &AirBrakeData, max_force: f32) {
        let full = data.pressure_for_max_force;
        self.force = if full <= 0.0 {
            0.0
        } else if self.cylinder <= full {
            max_force * (self.cylinder / full)
        } else {
            max_force
        };
    }

    /// 0x180bf7530: the brake has a distributor.
    fn with_distributor(&mut self, dt: f32, data: &AirBrakeData, d: &Distributor, max_force: f32) {
        let gain = data.pressure_gain;
        if self.main_pipe > self.aux_reservoir && self.max_aux_reservoir > self.aux_reservoir {
            let moved = self
                .main_pipe
                .min((self.main_pipe - self.aux_reservoir).min(dt * self.aux_charge_rate));
            self.aux_reservoir += gain * moved;
            self.main_pipe -= moved;
        }
        if d.max_emergency_res_pressure > self.emergency_reservoir
            && self.main_pipe > self.emergency_reservoir
        {
            let moved = self.main_pipe.min(
                (self.main_pipe - self.emergency_reservoir).min(dt * self.emergency_charge_rate),
            );
            self.emergency_reservoir += gain * moved;
            self.main_pipe -= moved;
        }
        let ratio = d.train_pipe_control_ratio;
        let wanted = ((d.normal_full_release_pressure - self.pipe) * ratio)
            .max(0.0)
            .min(d.emergency_application_pressure);
        if wanted <= self.cylinder {
            self.cylinder -= (self.cylinder - wanted).min(dt * data.max_release_rate);
        } else {
            let moved = ((wanted - self.cylinder).min(dt * data.max_application_rate) * ratio)
                .min(self.aux_reservoir);
            self.cylinder += moved;
            self.aux_reservoir -= moved / ratio;
        }
        self.update_force(data, max_force);
    }

    /// 0x180bf7950: a plain triple valve.
    fn without_distributor(&mut self, dt: f32, data: &AirBrakeData, max_force: f32) {
        let ratio = data.triple_valve_ratio;
        let mut retained = 0.0;
        if data.auxiliary.is_some() {
            if self.retainer_state == 2 && data.retainer_type == 1 {
                retained = 20.0;
            } else if self.retainer_state == 8 && data.retainer_type != 0 {
                retained = 10.0;
            }
        }
        let aux = self.aux_reservoir;
        let pipe = self.pipe;
        let floor = self.target_cylinder.max(retained);
        if pipe > aux + 0.01 || (pipe > aux && self.pipe_trend == 1) || aux <= pipe {
            self.pipe_trend = 1;
            if data.equipment_type == 2 || data.equipment_type == 3 {
                if data.graduated_release {
                    let mut drop = ratio * (self.pipe - aux);
                    if self.cylinder - drop > floor {
                        drop = self.cylinder - floor;
                    }
                    self.cylinder =
                        (self.cylinder - (dt * data.max_release_rate).min(drop)).max(0.0);
                } else {
                    self.cylinder -= self.cylinder.min(dt * data.max_release_rate);
                }
            }
            if floor > 0.0 {
                self.cylinder = self.cylinder.max(floor.min(self.aux_reservoir));
            }
        } else {
            self.pipe_trend = 2;
            let moved = ((aux - pipe) / (ratio + 1.0))
                .min(dt * data.max_application_rate)
                .min(aux - self.cylinder);
            if moved > 0.0 {
                self.cylinder = (ratio * moved + self.cylinder).min(data.max_cylinder_pressure);
                self.aux_reservoir -= self.aux_reservoir.min(moved);
            }
        }
        self.update_force(data, max_force);
    }

    /// 0x180bf7780: retainers hold or top up the cylinder.
    fn retainers(&mut self, dt: f32, data: &AirBrakeData) {
        let ratio = data.triple_valve_ratio;
        match self.retainer_state {
            2 if self.cylinder < 20.0 => {
                let room = 20.0 - self.cylinder;
                let moved = room
                    .min(dt * data.max_application_rate)
                    .min(ratio * self.aux_reservoir);
                self.fill(moved, ratio);
            }
            4 if self.pipe > self.aux_reservoir => {
                self.cylinder -= self.cylinder.min(data.retainer_slow_release_rate * dt);
            }
            8 if data.retainer_type == 2 && self.cylinder < 10.0 => {
                let room = 10.0 - self.cylinder;
                let moved = room
                    .min(dt * data.max_release_rate)
                    .min(ratio * self.aux_reservoir);
                self.fill(moved, ratio);
            }
            _ => {}
        }
    }

    fn fill(&mut self, moved: f32, ratio: f32) {
        self.cylinder += moved;
        self.aux_reservoir -= moved / ratio;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data() -> AirBrakeData {
        AirBrakeData {
            equipment_type: 2,
            graduated_release: false,
            max_release_rate: 2.0,
            max_application_rate: 4.0,
            max_cylinder_pressure: 60.0,
            pressure_for_max_force: 50.0,
            max_system_pressure: 90.0,
            min_system_pressure: 0.0,
            triple_valve_ratio: 2.5,
            retainer_type: 0,
            retainer_slow_release_rate: 1.0,
            pressure_gain: 1.0,
            auxiliary: None,
            emergency: None,
            distributor: None,
        }
    }

    #[test]
    fn a_charged_brake_stays_released() {
        let d = data();
        let mut b = AirBrake::new(&d);
        b.step(0.1, &d, 100.0);
        assert_eq!(b.cylinder, 0.0);
        assert_eq!(b.force, 0.0);
        assert_eq!(b.pipe_trend, 1);
    }

    #[test]
    fn a_pipe_reduction_applies_the_cylinder_and_the_force_follows() {
        let d = data();
        let mut b = AirBrake::new(&d);
        b.pipe = 80.0;
        b.step(0.1, &d, 100.0);
        // moved = min(10 / 3.5, 0.4, 90) = 0.4 ; cylinder 2.5 * 0.4 = 1
        assert!((b.cylinder - 1.0).abs() < 1e-5);
        assert!((b.aux_reservoir - 89.6).abs() < 1e-4);
        assert!((b.force - 2.0).abs() < 1e-4);
        assert_eq!(b.pipe_trend, 2);
    }

    #[test]
    fn recharging_the_pipe_releases_the_cylinder() {
        let d = data();
        let mut b = AirBrake::new(&d);
        b.cylinder = 1.0;
        b.aux_reservoir = 85.0;
        b.pipe = 90.0;
        b.step(0.1, &d, 100.0);
        assert!((b.cylinder - 0.8).abs() < 1e-5);
    }

    #[test]
    fn the_force_caps_at_the_pressure_for_max_force() {
        let d = data();
        let mut b = AirBrake::new(&d);
        b.cylinder = 55.0;
        b.pipe = 89.0;
        b.aux_reservoir = 90.0;
        b.step(0.0, &d, 100.0);
        assert_eq!(b.force, 100.0);
    }

    #[test]
    fn a_distributor_asks_for_cylinder_pressure_from_the_pipe_drop() {
        let mut d = data();
        d.distributor = Some(Distributor {
            normal_full_release_pressure: 5.0,
            train_pipe_control_ratio: 2.0,
            max_emergency_res_pressure: 0.0,
            emergency_application_pressure: 8.0,
        });
        d.max_system_pressure = 5.0;
        d.pressure_for_max_force = 4.0;
        let mut b = AirBrake::new(&d);
        b.pipe = 4.0;
        b.step(1.0, &d, 80.0);
        // wanted = (5 - 4) * 2 = 2 ; moved = min(2, 4) * 2 = 4 capped by aux 5 ; cylinder jumps
        assert!(b.cylinder > 0.0);
        assert!(b.force > 0.0);
    }

    #[test]
    fn the_high_pressure_retainer_tops_the_cylinder_up_to_20() {
        let mut d = data();
        d.retainer_type = 1;
        let mut b = AirBrake::new(&d);
        b.retainer_state = 2;
        b.step(1.0, &d, 100.0);
        assert!(b.cylinder > 0.0 && b.cylinder <= 20.0);
    }

    #[test]
    fn the_reservoirs_start_charged() {
        let mut d = data();
        d.auxiliary = Some(Auxiliary {
            max_charging_rate: 3.0,
            max_reservoir_pressure: 70.0,
        });
        let b = AirBrake::new(&d);
        assert_eq!(b.aux_reservoir, 90.0);
        assert_eq!(b.max_aux_reservoir, 70.0);
    }
}

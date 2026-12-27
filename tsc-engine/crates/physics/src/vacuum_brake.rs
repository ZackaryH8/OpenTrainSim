//! A vehicle's vacuum brake: the chamber the pipe exhausts and restores, and the force it makes.
//!
//! Spec: `tsc-spec/specs/brakes.md`, "Vacuum brake" (`cEngineSimVacuumBrake`, IDA 0x180bfbc90).
//! Pressures are psi of vacuum, so a high value is a released brake. The blueprint gives inches of
//! mercury; the game converts the pressures but uses the chamber's rates as they are, as psi.

use saves::Archive;

/// What the vacuum brake takes from its blueprint (`cTrainVacuumBrakeDataBlueprint`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VacuumData {
    /// Psi per second, the blueprint's number unconverted.
    pub max_release_rate: f32,
    /// The same.
    pub max_application_rate: f32,
    /// `MaxCylinderPressure`: the chamber's vacuum with the brake off.
    pub max_cylinder_pressure: f32,
    /// The force is full at this chamber vacuum and below.
    pub pressure_for_max_force: f32,
    pub max_system_pressure: f32,
    pub min_system_pressure: f32,
}

/// The state of one vacuum brake.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VacuumBrake {
    /// The chamber vacuum (`CylinderPressure`).
    pub chamber: f32,
    /// `VacuumBrakePipePressure`.
    pub pipe: f32,
}

impl VacuumBrake {
    /// A released brake.
    pub fn new(data: &VacuumData) -> Self {
        Self {
            chamber: data.max_cylinder_pressure,
            pipe: data.max_system_pressure,
        }
    }

    pub(crate) fn keep(&mut self, archive: &mut Archive) {
        archive.value("chamber", &mut self.chamber);
        archive.value("pipe", &mut self.pipe);
    }

    /// One step of `dt` seconds. A pipe above the chamber restores its vacuum, taking half as
    /// much out of the pipe; a pipe below lets it fall.
    pub fn step(&mut self, dt: f32, data: &VacuumData) {
        if self.pipe > self.chamber {
            let mut moved =
                (self.pipe * 2.0).min((dt * data.max_release_rate).min(self.pipe - self.chamber));
            let room = data.max_cylinder_pressure - self.chamber;
            if room <= moved {
                moved = room;
            }
            self.chamber += moved;
            self.pipe -= moved * 0.5;
        } else if self.chamber > self.pipe {
            self.chamber -= (dt * data.max_application_rate).min(self.chamber - self.pipe);
        }
    }

    /// How far the brake is applied, 0 to 1.
    pub fn fraction(&self, data: &VacuumData) -> f32 {
        let (full, max) = (data.pressure_for_max_force, data.max_cylinder_pressure);
        if full <= self.chamber && max > full {
            ((max - self.chamber) / (max - full)).max(0.0)
        } else {
            1.0
        }
    }

    /// Sets the chamber from how far another vehicle's brake is applied.
    pub fn set_fraction(&mut self, data: &VacuumData, fraction: f32) {
        self.chamber = data.max_cylinder_pressure * (1.0 - fraction);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The Class 101 trailer.
    const DATA: VacuumData = VacuumData {
        max_release_rate: 1.0,
        max_application_rate: 1.0,
        max_cylinder_pressure: 21.0,
        pressure_for_max_force: 0.0,
        max_system_pressure: 21.0,
        min_system_pressure: 0.0,
    };

    #[test]
    fn losing_vacuum_in_the_pipe_applies_the_brake() {
        let mut brake = VacuumBrake::new(&DATA);
        assert_eq!(brake.fraction(&DATA), 0.0);
        brake.pipe = 0.0;
        brake.step(7.0, &DATA);
        assert_eq!(brake.chamber, 14.0);
        assert!((brake.fraction(&DATA) - 1.0 / 3.0).abs() < 1e-6);
    }

    #[test]
    fn restoring_the_pipe_releases_and_uses_half_from_the_pipe() {
        let mut brake = VacuumBrake::new(&DATA);
        brake.chamber = 10.0;
        brake.step(2.0, &DATA);
        assert_eq!(brake.chamber, 12.0);
        assert_eq!(brake.pipe, 20.0);
    }

    #[test]
    fn a_fraction_sets_the_chamber() {
        let mut brake = VacuumBrake::new(&DATA);
        brake.set_fraction(&DATA, 0.5);
        assert_eq!(brake.chamber, 10.5);
    }
}

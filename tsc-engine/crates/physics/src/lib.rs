//! How a train moves along a line: traction, resistance and gradient.
//!
//! Spec: `tsc-spec/specs/physics.md`. Forces are in kN, masses in tonnes, speeds in m/s, so
//! `a = F / m` comes out in m/s². Nothing here knows about the track or the files: the caller
//! says how steep the track is and where the controls are.

mod air_brake;
mod brake_gear;
mod comfort;
mod consist;
mod curve;
mod dynamic_brake;
mod handle_valve;
pub mod sway;
mod vacuum_brake;

pub use air_brake::{AirBrake, AirBrakeData, Auxiliary, Distributor, Emergency};
pub use brake_gear::{
    AirSystem, AirUnit, BAR_PER_PSI, BrakeGear, KILONEWTONS_PER_POUND_FORCE, PSI_PER_INCH, Pipes,
    VacuumUnit, Valve,
};
pub use comfort::Passenger;
pub use consist::{
    Car, Consist, Contact, Controls, Coupler, DEFAULT_BRAKE, Diesel, Electric, EmergencyEvent,
    Engine, Gear, GearUnit, Geared, LOCO_BRAKE_CONTROL, Meeting, Resistance, TRAIN_BRAKE_CONTROL,
};
pub use curve::Curve;
pub use dynamic_brake::DynamicBrake;
pub use handle_valve::{BrakeRates, ControlData, HandleValve};
pub use vacuum_brake::{VacuumBrake, VacuumData};

/// The physics runs in steps of this many seconds, whatever the frame rate.
pub const STEP: f64 = 1.0 / 60.0;

//! The vehicles, bogies and couplings of a train that is heard, as their sounds need them.

use std::path::Path;
use std::sync::Arc;

use assets::Library;
use glam::{DVec3, Vec3};
use sound::{ProxyControl, ProxyId};
use world::VehicleBlueprint;

use super::parts::{Component, Controls, axle_offsets};

/// A vehicle to give a voice.
pub struct AudioVehicle<'a> {
    /// Its blueprint file.
    pub path: &'a Path,
    pub blueprint: &'a VehicleBlueprint,
    /// Faces the back of the train.
    pub flipped: bool,
    /// An engine out of use (`DisabledEngine`).
    pub disabled: bool,
}

pub struct Car {
    pub components: Vec<Component>,
    /// Its own speed, positive towards the front of the train.
    pub speed: f32,
    pub flipped: bool,
    /// Set when the vehicle is one of the three, and cleared when it stops being unless
    /// it is an engine.
    pub switched_on: bool,
    /// An engine (locomotive or powered unit) stays switched on: only the engine interface
    /// keeps its sounds on.
    pub engine: bool,
    /// An engine that is out of use makes no sound.
    pub disabled: bool,
    pub length: f32,
    /// Metres from the front of the train to its middle.
    pub behind: f32,
    /// What its couplings sound like.
    pub coupling: Option<Arc<ProxyControl>>,
    /// The names of its animations.
    pub animations: Vec<String>,
    pub previous: Option<DVec3>,
}

impl Car {
    /// 1 if forwards on the vehicle is towards the back of the train, else -1.
    pub fn backwards(&self) -> f32 {
        if self.flipped { 1.0 } else { -1.0 }
    }
}

pub struct Bogie {
    pub car: usize,
    pub name: String,
    pub control: Arc<ProxyControl>,
    /// From the middle of the vehicle, in the vehicle's axes.
    pub offset: Vec3,
    /// Metres it is forwards of the middle of its vehicle's length, the way the vehicle faces.
    pub forward: f32,
    /// Metres from the front of the train.
    pub behind: f32,
    /// Its axles, metres forwards of it.
    pub axles: Vec<f32>,
    pub proxy: Option<ProxyId>,
    pub joint_count: f32,
    pub curvature: f32,
}

/// A coupling heard as it joins or parts.
pub struct Joint {
    pub proxy: ProxyId,
    /// The vehicle it is on, and metres along it from its middle.
    pub car: usize,
    pub along: f32,
    /// What `CouplingState` is to become: 1 joined, -1 parted.
    pub state: f32,
}

impl Car {
    pub fn new(library: &Library, vehicle: &AudioVehicle, controls: &mut Controls) -> Self {
        let blueprint = vehicle.blueprint;
        Self {
            components: controls.components(library, vehicle.path),
            switched_on: false,
            engine: blueprint.engine_simulation.is_some(),
            disabled: vehicle.disabled,
            length: (blueprint.front_pivot - blueprint.back_pivot).abs(),
            behind: 0.0,
            speed: 0.0,
            flipped: vehicle.flipped,
            coupling: controls.load(library, &blueprint.coupling_audio),
            animations: blueprint
                .animations
                .named
                .iter()
                .map(|named| named.id.clone())
                .collect(),
            previous: None,
        }
    }
}

/// The bogies of a vehicle that make a sound.
pub fn bogies_of(
    library: &Library,
    car: usize,
    vehicle: &AudioVehicle,
    controls: &mut Controls,
) -> Vec<Bogie> {
    let blueprint = vehicle.blueprint;
    let name = &blueprint.bogie_audio;
    let Some(control) = controls.load(library, name) else {
        return Vec::new();
    };
    let bogies = blueprint.bogies.iter().filter_map(|bogie| {
        let axles = axle_offsets(library, &bogie.blueprint);
        (!axles.is_empty()).then(|| Bogie {
            car,
            name: name.clone(),
            control: control.clone(),
            offset: Vec3::new(0.0, bogie.up, bogie.forward),
            forward: bogie.forward - blueprint.origin_behind_middle(),
            behind: 0.0,
            axles,
            proxy: None,
            joint_count: 0.0,
            curvature: 0.0,
        })
    });
    bogies.collect()
}

/// Works out where the vehicles and bogies are from the front of the train, and puts the bogies in
/// that order.
pub fn lay_out(cars: &mut [Car], bogies: &mut Vec<Bogie>) {
    let mut front = 0.0;
    for car in cars.iter_mut() {
        car.behind = front + car.length / 2.0;
        front += car.length;
    }
    bogies.retain(|bogie| bogie.car < cars.len());
    for bogie in bogies.iter_mut() {
        let car = &cars[bogie.car];
        bogie.behind = car.behind + car.backwards() * bogie.forward;
    }
    // By vehicle first: the bogies of two vehicles may overlap.
    bogies.sort_by(|a, b| a.car.cmp(&b.car).then(a.behind.total_cmp(&b.behind)));
}

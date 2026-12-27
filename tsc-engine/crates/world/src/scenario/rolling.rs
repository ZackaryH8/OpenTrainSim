//! Scenarios that start with the player's train on the move (`StartingSave.bin`; spec:
//! `save-load.md`, "Rolling starts").

use super::read::read_consist;
use super::*;

/// The player's train as the scenario's author saved it. It takes the place of the one in
/// `Scenario.bin`.
#[derive(Debug, Clone, PartialEq)]
pub struct RollingStart {
    /// With each vehicle's speed.
    pub consist: Consist,
    /// The controls of each vehicle that has any, front to back.
    pub controls: Vec<Vec<SavedControl>>,
    /// The level of each hold of each vehicle that has any, front to back.
    pub cargo: Vec<Vec<f32>>,
}

/// Where a control was. They are in the order of the vehicle's blueprint, without names.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SavedControl {
    pub value: f32,
    /// Where it was going, if it was on its way.
    pub target: Option<f32>,
}

impl RollingStart {
    /// Reads `StartingSave.bin`.
    pub fn read(bytes: &[u8]) -> Result<Self, Error> {
        // The root is named after the scenario.
        read(bytes, |root| {
            let mut consist = None;
            let mut controls: Vec<Vec<SavedControl>> = Vec::new();
            let mut cargo = Vec::new();
            for part in root.direct_objects() {
                match part.class() {
                    "cConsist" if consist.is_none() => consist = Some(read_consist(part)?),
                    // Heads the controls of a vehicle.
                    "cControlContainer" => controls.push(Vec::new()),
                    "cControlContainer::cChildControl" => {
                        let own = controls.last_mut();
                        let own = own.ok_or_else(|| part.missing("cControlContainer"))?;
                        let target = part.find_f32("Target");
                        own.push(SavedControl {
                            value: part.f32("CurrentValue")?,
                            target: target.filter(|_| part.flag("Animating")),
                        });
                    }
                    "cCargoComponent::cCargoComponentSave" => {
                        let holds = part.objects("Cargo");
                        cargo.push(holds.filter_map(|hold| hold.find_f32("Level")).collect());
                    }
                    _ => {}
                }
            }
            Ok(Some(Self {
                consist: consist.ok_or_else(|| root.missing("cConsist"))?,
                controls,
                cargo,
            }))
        })?
        .ok_or(Error::NoFile("StartingSave"))
    }

    /// The speed of each vehicle along the train, metres per second, forwards being the way its
    /// front vehicle is in front.
    pub fn speeds(&self) -> impl Iterator<Item = f64> {
        // The file has them the way each vehicle faces.
        self.consist.vehicles.iter().map(|vehicle| {
            let speed = f64::from(vehicle.speed);
            if vehicle.flipped { -speed } else { speed }
        })
    }
}

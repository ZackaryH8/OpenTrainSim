//! What the HUD shows of the driven train.

use std::path::PathBuf;
use std::sync::Arc;

use controls::Notch;

use super::control::{self, Dial};

/// A lever's place between its ends.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lever {
    pub value: f32,
    pub min: f32,
    pub max: f32,
}

impl Lever {
    /// 0 at the minimum, 1 at the maximum.
    pub(crate) fn fraction(self) -> f32 {
        if self.max > self.min {
            ((self.value - self.min) / (self.max - self.min)).clamp(0.0, 1.0)
        } else {
            0.0
        }
    }

    /// What it reads without a notch name: 100 times its value, but for a lever that does power
    /// and brake -100 to 100 over its range (0x180f02420).
    pub(crate) fn percent(self, combined: bool) -> f32 {
        if combined && self.max > self.min {
            (self.value - self.min) * 200.0 / (self.max - self.min) - 100.0
        } else {
            self.value * 100.0
        }
    }
}

/// Which of the game's layouts a vehicle has by its engine.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum EngineKind {
    Electric,
    /// A diesel without a gear lever.
    #[default]
    Diesel,
    Geared,
    Steam,
}

/// The files of the HUD layouts that come with a vehicle.
#[derive(Debug, PartialEq)]
pub struct OwnLayouts {
    pub full: Option<PathBuf>,
    pub minimal: Option<PathBuf>,
    /// The picture they use besides the game's.
    pub picture: Option<PathBuf>,
}

/// What the driven train reads.
#[derive(Debug, Clone, Default)]
pub struct Reading {
    /// Metres per second, negative when going backwards.
    pub speed: f64,
    /// Metres per second squared.
    pub acceleration: f64,
    pub power: Option<Lever>,
    /// The separate train brake lever; `None` if the power lever brakes too.
    pub brake: Option<Lever>,
    /// The power lever is a `ThrottleAndBrake`.
    pub combined: bool,
    /// -1, 0 or 1.
    pub reverser: f32,
    /// The reverser's lever as it stands.
    pub direction: Option<Lever>,
    /// The notch the power lever, the reverser and the brake lever are in, for those whose
    /// blueprint shows its name.
    pub notches: [Option<Notch>; 3],
    /// Whether a tutorial points out the power lever, the reverser and the brake lever.
    pub pointed_out: [bool; 3],
    pub pipe_bar: f32,
    pub cylinder_bar: f32,
    /// The controls of the game's layouts by their numbers.
    pub dials: Vec<(u32, Dial)>,
    /// The brake the layouts' one brake slider works, and those it can.
    pub hand: Option<u32>,
    pub brakes: Vec<u32>,
    /// What the train brake does, by its state (`controls::BRAKE_STATES`).
    pub brake_state: Option<usize>,
    /// How full the tank of diesel is, 0 to 1.
    pub fuel: Option<f32>,
    pub engine: EngineKind,
    /// The vehicle's own layouts.
    pub layouts: Option<Arc<OwnLayouts>>,
}

impl Reading {
    /// What is written on the power lever (0), the reverser (1) or the brake lever (2).
    pub(crate) fn label(&self, index: usize) -> String {
        if let Some(notch) = &self.notches[index] {
            return notch.name.clone();
        }
        let lever = [self.power, self.direction, self.brake][index];
        let Some(lever) = lever else {
            return "-".to_owned();
        };
        // Whole percents, cut off as the game does.
        format!("{}%", lever.percent(index == 0 && self.combined) as i32)
    }

    /// What lies behind the lever's readout, if its notch has a colour.
    pub(crate) fn colour(&self, index: usize) -> Option<[f32; 4]> {
        let colour = self.notches[index].as_ref()?.colour;
        (colour[3] > 0.0).then_some(colour)
    }

    /// The control a layout has by number. The brake slider is that of the brake in hand.
    pub fn dial(&self, id: u32) -> Option<&Dial> {
        let id = if id == control::TRAIN_BRAKE {
            self.hand?
        } else {
            id
        };
        let found = self.dials.iter().find(|(own, _)| *own == id);
        found.map(|(_, dial)| dial)
    }
}

/// `size`, or smaller so that a text `width` wide at that size fits in `room`.
pub(crate) fn fitted(size: f32, width: f32, room: f32) -> f32 {
    if width > room {
        size * room / width
    } else {
        size
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_notch_name_goes_before_the_percentage() {
        let lever = Lever {
            value: 0.5,
            min: 0.0,
            max: 1.0,
        };
        let mut reading = Reading {
            power: Some(lever),
            direction: Some(Lever {
                value: -1.0,
                min: -1.0,
                max: 1.0,
            }),
            ..Reading::default()
        };
        let labels = |reading: &Reading| [0, 1, 2].map(|i| reading.label(i));
        assert_eq!(labels(&reading), ["50%", "-100%", "-"]);
        reading.combined = true;
        assert_eq!(labels(&reading), ["0%", "-100%", "-"]);
        let notch = |name: &str, alpha| {
            Some(Notch {
                name: name.into(),
                value: 0.0,
                colour: [1.0, 0.0, 0.0, alpha],
            })
        };
        reading.notches = [notch("150 kN", 1.0), notch("Cab on", 0.0), None];
        let red = Some([1.0, 0.0, 0.0, 1.0]);
        assert_eq!([0, 1, 2].map(|i| reading.colour(i)), [red, None, None]);
        assert_eq!(
            [0, 1, 2].map(|i| reading.label(i)),
            ["150 kN", "Cab on", "-"]
        );
        assert_eq!(fitted(12.0, 100.0, 50.0), 6.0);
    }

    #[test]
    fn a_lever_with_braking_reads_below_zero() {
        let lever = Lever {
            value: -0.5,
            min: -1.0,
            max: 1.0,
        };
        assert_eq!((lever.fraction(), lever.percent(false)), (0.25, -50.0));
        // One lever for both, from 0 to 1: a quarter of the way is half the braking.
        let lever = Lever {
            value: 0.25,
            min: 0.0,
            max: 1.0,
        };
        assert_eq!((lever.percent(false), lever.percent(true)), (25.0, -50.0));
    }
}

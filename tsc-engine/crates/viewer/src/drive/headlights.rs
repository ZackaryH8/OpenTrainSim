//! Which head and tail lights of a train are lit (spec: `lights.md`, "Vehicle lights").
//!
//! Lights named `Fwd_…` and `Bwd_…` are lit by the driver's `Headlights` control. `Fwd` and `Bwd`
//! are the way of travel, so `Fwd_Taillight` stands at the back of its vehicle. The nodes of a
//! vehicle's own model with `_fwdhead` and the like in their names show and hide with them.

use std::collections::HashMap;

/// The state each of `Fwd_Headlight`, `Fwd_Taillight`, `Bwd_Headlight` and `Bwd_Taillight` is
/// asked for on one vehicle; `None` is off.
pub type Channels = [Option<u8>; 4];

const PREFIXES: [&str; 4] = [
    "fwd_headlight",
    "fwd_taillight",
    "bwd_headlight",
    "bwd_taillight",
];

/// The channel and state number of a head or tail light, from its child name in lower case.
///
/// The number is the one character after the prefix, and only counts if more follows it, so the
/// `_01`, `_02` of installed blueprints are all state 0.
pub fn named(name: &str) -> Option<(usize, u8)> {
    PREFIXES.iter().enumerate().find_map(|(channel, prefix)| {
        let rest = &name.as_bytes()[name.find(prefix)? + prefix.len()..];
        let state = match rest {
            [digit @ b'0'..=b'9', _, ..] => digit - b'0',
            _ => 0,
        };
        Some((channel, state))
    })
}

const NODES: [&str; 4] = ["_fwdhead", "_fwdtail", "_revhead", "_revtail"];

/// The channel and state number of a lamp node of a model. The number is up to two digits after
/// the prefix, and only counts if two characters or more follow it.
pub fn node(name: &str) -> Option<(usize, u8)> {
    NODES.iter().enumerate().find_map(|(channel, prefix)| {
        let rest = &name.as_bytes()[name.find(prefix)? + prefix.len()..];
        let digits = rest.get(..2).unwrap_or_default().iter();
        let state = digits
            .take_while(|byte| byte.is_ascii_digit())
            .fold(0, |state, digit| state * 10 + (digit - b'0'));
        Some((channel, state))
    })
}

/// Which lamp nodes of a vehicle's own model show.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LampNodes {
    pub channels: Channels,
    /// What scripts have set since the channels last had their way, by node.
    scripted: HashMap<String, bool>,
}

impl LampNodes {
    /// Takes the lamp nodes a script has just set out of `nodes`, and returns how the lamps are if
    /// that is not as in `last`. With `anew` they are set by their channels, whatever scripts did
    /// before: every frame for a train the dispatcher holds, for others when any light of the
    /// train is asked for, so that a script's setting lasts until then.
    pub fn follow(
        last: Option<&Self>,
        channels: Channels,
        anew: bool,
        nodes: &mut HashMap<String, bool>,
    ) -> Option<Self> {
        let written = nodes.extract_if(|name, _| node(name).is_some());
        let mut now = match last {
            Some(last) if !anew && last.channels == channels => last.clone(),
            _ => Self {
                channels,
                scripted: HashMap::new(),
            },
        };
        now.scripted.extend(written);
        (last != Some(&now)).then_some(now)
    }

    /// Whether a node shows, if it is a lamp.
    pub fn shows(&self, name: &str) -> Option<bool> {
        let (channel, state) = node(name)?;
        let mut scripted = self.scripted.iter();
        let scripted = scripted.find(|(node, _)| node.eq_ignore_ascii_case(name));
        Some(scripted.map_or(self.channels[channel] == Some(state), |(_, shown)| *shown))
    }
}

/// The lights the computer asks of a train it drives.
#[derive(Debug, Clone)]
pub struct Driven {
    /// Whether the front of the train leads.
    pub front: bool,
    /// Of each vehicle, front to back.
    pub channels: Vec<Channels>,
    /// It asks again every frame, over what scripts do, until its way ends.
    pub held: bool,
}

/// The head light state asked of a train the computer drives, from the maximum of its driver's
/// `Headlights` control: 0 if there is none. One that goes to 2 has no states, only directions.
pub fn driven_state(maximum: Option<f32>) -> u8 {
    u8::from(maximum.is_some_and(|maximum| maximum != 2.0))
}

/// How strongly a vehicle's light is on, 0 to 1. `script` is what `Activate` last set.
pub fn strength(
    name: Option<&str>,
    day_night: bool,
    darkness: f32,
    script: Option<bool>,
    channels: Channels,
) -> f32 {
    let on = |on: bool| f32::from(u8::from(on));
    match (script, name.and_then(named)) {
        (Some(active), _) => on(active),
        (None, _) if day_night => darkness,
        (None, Some((channel, state))) => on(channels[channel] == Some(state)),
        (None, None) => 1.0,
    }
}

/// What the `Headlights` control asks of the train.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Request {
    #[default]
    Off,
    /// Tail lights at both ends.
    Tails,
    /// Head lights at one end and tail lights at the other. `forward` is the way the driver
    /// faces (single vehicle) or goes.
    Driving { forward: bool, state: u8 },
}

impl Request {
    /// From the control's value and maximum, and the `Reverser`. A control that goes to 2 is
    /// off, one way, the other way; any other is off, tails, then head light states.
    pub fn read(value: f32, maximum: f32, reverser: f32) -> Self {
        let value = (value + 0.5).floor().clamp(0.0, 11.0) as u8;
        match value {
            0 => Self::Off,
            1 | 2 if maximum == 2.0 => Self::Driving {
                forward: value == 1,
                state: 0,
            },
            _ if maximum == 2.0 => Self::Off,
            1 => Self::Tails,
            _ => Self::Driving {
                forward: reverser >= 0.0,
                state: value - 2,
            },
        }
    }

    /// The channels of each vehicle, front to back. Only the two ends of a train are lit.
    pub fn channels(self, flipped: &[bool], driver: usize) -> Vec<Channels> {
        let mut cars = vec![Channels::default(); flipped.len()];
        let Some(last) = flipped.len().checked_sub(1) else {
            return cars;
        };
        // A light at the end of vehicle `car` that looks towards the front of the train, or
        // towards the back: `tail` picks the tail light that stands there.
        let mut light = |car: usize, to_front: bool, tail: bool, state: u8| {
            // A head light looks the way its name says, a tail light the other way.
            let backwards = (to_front == flipped[car]) != tail;
            cars[car][usize::from(backwards) * 2 + usize::from(tail)] = Some(state);
        };
        match self {
            Self::Off => {}
            Self::Tails => {
                light(0, true, true, 0);
                light(last, false, true, 0);
            }
            Self::Driving { forward, state } => {
                // One vehicle takes the direction as its own.
                let to_front = if last == 0 {
                    forward != flipped[0]
                } else {
                    forward != flipped.get(driver).copied().unwrap_or(false)
                };
                let (head, tail) = if to_front { (0, last) } else { (last, 0) };
                light(head, to_front, false, state);
                light(tail, !to_front, true, 0);
            }
        }
        cars
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ON: Option<u8> = Some(0);

    fn driving(forward: bool) -> Request {
        Request::Driving { forward, state: 0 }
    }

    #[test]
    fn lamp_nodes_are_found_by_name() {
        assert_eq!(node("lights_fwdhead"), Some((0, 0)));
        assert_eq!(node("1_0500_taillamp_revtail"), Some((3, 0)));
        assert_eq!(node("lights_revhead1"), Some((2, 0)));
        assert_eq!(node("lights_fwdtail01"), Some((1, 1)));
        assert_eq!(node("headlight"), None);
    }

    #[test]
    fn channels_show_lamp_nodes_until_a_script_does() {
        let mut nodes = HashMap::from([("body".to_owned(), true)]);
        let front = [ON, None, None, None];
        let first = LampNodes::follow(None, front, false, &mut nodes).unwrap();
        assert_eq!(first.shows("lights_fwdhead"), Some(true));
        assert_eq!(first.shows("lights_revtail"), Some(false));
        assert_eq!(first.shows("body"), None);
        assert_eq!(nodes.len(), 1);

        nodes.insert("lights_revtail".into(), true);
        let set = LampNodes::follow(Some(&first), front, false, &mut nodes).unwrap();
        assert_eq!(set.shows("lights_revtail"), Some(true));
        assert_eq!(nodes.len(), 1);
        assert!(LampNodes::follow(Some(&set), front, false, &mut nodes).is_none());
        // The dispatcher has its way again in the next frame, and so has a new request.
        let held = LampNodes::follow(Some(&set), front, true, &mut nodes);
        assert_eq!(held.as_ref(), Some(&first));
        let off = LampNodes::follow(Some(&set), [None; 4], false, &mut nodes).unwrap();
        assert_eq!(off.shows("lights_revtail"), Some(false));
    }

    #[test]
    fn the_computer_asks_by_the_range_of_the_control() {
        assert_eq!(driven_state(None), 0);
        assert_eq!(driven_state(Some(2.0)), 0);
        assert_eq!(driven_state(Some(3.0)), 1);
    }

    #[test]
    fn head_lights_lead_and_tail_lights_follow() {
        let cars = driving(true).channels(&[false, false, false], 0);
        assert_eq!(cars[0], [ON, None, None, None]);
        assert_eq!(cars[1], [None; 4]);
        assert_eq!(cars[2], [None, ON, None, None]);
        let cars = driving(false).channels(&[false, false], 0);
        assert_eq!(cars[0], [None, None, None, ON]);
        assert_eq!(cars[1], [None, None, ON, None]);
    }

    #[test]
    fn turned_vehicles_use_their_other_end() {
        let cars = driving(true).channels(&[true, true], 0);
        // Forwards for the driver, who faces the back of the train.
        assert_eq!(cars[1], [ON, None, None, None]);
        assert_eq!(cars[0], [None, ON, None, None]);
        let cars = driving(true).channels(&[false, true], 0);
        assert_eq!(cars[0], [ON, None, None, None]);
        assert_eq!(cars[1], [None, None, None, ON]);
    }

    #[test]
    fn one_vehicle_has_both() {
        for flipped in [false, true] {
            assert_eq!(
                driving(true).channels(&[flipped], 0)[0],
                [ON, ON, None, None]
            );
            assert_eq!(
                driving(false).channels(&[flipped], 0)[0],
                [None, None, ON, ON]
            );
        }
        assert_eq!(
            Request::Tails.channels(&[false], 0)[0],
            [None, ON, None, ON]
        );
    }

    #[test]
    fn the_control_is_read_by_its_range() {
        assert_eq!(Request::read(0.2, 3.0, 1.0), Request::Off);
        assert_eq!(Request::read(1.0, 3.0, 1.0), Request::Tails);
        assert_eq!(
            Request::read(3.0, 3.0, -1.0),
            Request::Driving {
                forward: false,
                state: 1
            }
        );
        assert_eq!(Request::read(1.0, 2.0, -1.0), driving(true));
        assert_eq!(Request::read(2.0, 2.0, 1.0), driving(false));
    }

    #[test]
    fn numbered_names_are_state_0_unless_the_digit_comes_first() {
        assert_eq!(named("fwd_headlight_01"), Some((0, 0)));
        assert_eq!(named("bwd_taillight_2"), Some((3, 0)));
        assert_eq!(named("fwd_headlight1"), Some((0, 0)));
        assert_eq!(named("fwd_headlight2a"), Some((0, 2)));
        assert_eq!(named("cablight"), None);
    }

    #[test]
    fn scripts_win_and_unnamed_lights_start_on() {
        let off = Channels::default();
        assert_eq!(strength(Some("cablight"), false, 0.0, None, off), 1.0);
        assert_eq!(strength(Some("cablight"), true, 0.0, None, off), 0.0);
        assert_eq!(strength(Some("cablight"), true, 0.0, Some(true), off), 1.0);
        assert_eq!(
            strength(Some("fwd_headlight_01"), false, 0.0, None, off),
            0.0
        );
        let lit = [ON, None, None, None];
        assert_eq!(
            strength(Some("fwd_headlight_01"), false, 0.0, None, lit),
            1.0
        );
    }

    /// Installed trains that the computer drives show no head lamps at the back and no tail lamps
    /// at the front, whichever way they go, with their scripts loaded.
    #[test]
    #[ignore = "needs the game's files"]
    fn other_trains_show_the_lamps_of_their_ends() {
        use crate::drive::{Drive, Vehicle};
        let assets = world::install_dir().join("Assets").display().to_string();
        let library = std::sync::Arc::new(assets::Library::new(assets));
        let choices = crate::fleet::list(&library, &["Steam"]);
        for file in [
            "Class4652_SEG_4car.bin",
            "DVT_EC_AP.bin",
            "Class91_EC_AP.bin",
            "Class 365 Class 365 (AP) - Great Northern 4 Car AC.bin",
        ] {
            let choice = choices.iter().find(|choice| choice.file.ends_with(file));
            let Some(choice) = choice else {
                println!("{file} is not installed");
                continue;
            };
            let train = crate::fleet::open(&library, &choice.file).unwrap();
            let vehicles = || -> Vec<_> {
                let vehicles = train.vehicles.iter().map(|vehicle| Vehicle {
                    blueprint: vehicle.blueprint.clone(),
                    flipped: vehicle.flipped,
                    number: None,
                    cargo: None,
                    disabled: false,
                });
                vehicles.collect()
            };
            let mut drive = Drive::open_consist(&library, &vehicles(), train.driver, 0.0).unwrap();
            assert_eq!(drive.add_trains(&[vehicles()]), [true]);
            // On the move already when the camera comes near.
            let moving = dispatcher::Motion {
                speed: 10.0,
                metres: 0.3,
            };
            drive.carry(0, moving);
            drive.wake(0);
            for front in [true, false] {
                drive.light_ends(0, Some(front));
                for _ in 0..150 {
                    drive.carry(
                        0,
                        dispatcher::Motion {
                            speed: if front { 10.0 } else { -10.0 },
                            metres: 0.3,
                        },
                    );
                    drive.advance(1.0 / 30.0, 0.0);
                }
                let last = drive.others[0].fleet.len() - 1;
                for (car, unit) in drive.others[0].fleet.iter().enumerate() {
                    let model = library.find_model(&unit.opened.blueprint.geometry);
                    let Some((model, _)) = model else { continue };
                    let model = crate::loader::read_model(&model).unwrap();
                    let lamps = unit.lamps.as_ref().unwrap();
                    let maximum = unit.object.borrow().controls.maximum("Headlights");
                    let names = model.transforms.iter().map(|node| &node.name);
                    let shown: Vec<_> = names
                        .filter(|name| lamps.shows(name) == Some(true))
                        .collect();
                    println!("{file} front {front} car {car} of {last}: {maximum:?} {shown:?}");
                    let has = |end: &str| shown.iter().any(|name| name.contains(end));
                    let leads = car == if front { 0 } else { last };
                    let trails = car == if front { last } else { 0 };
                    assert!(leads || !has("head"), "a head lamp behind");
                    assert!(trails || !has("tail"), "a tail lamp ahead");
                    // The AP Class 365 has most of its lamps in a child, which its script works.
                    if let Some(lights) = unit.object.borrow().parts.get("lights") {
                        let lit = |node: &str| lights.nodes.get(node) == Some(&true);
                        assert_eq!((lit("hld") || lit("hln"), lit("tl")), (leads, trails));
                    }
                }
            }
        }
    }
}

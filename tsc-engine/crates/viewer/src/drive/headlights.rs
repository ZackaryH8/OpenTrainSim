//! Which head and tail lights of a train are lit (spec: `lights.md`, "Vehicle lights").
//!
//! Lights named `Fwd_…` and `Bwd_…` are lit by the driver's `Headlights` control. `Fwd` and `Bwd`
//! are the way of travel, so `Fwd_Taillight` stands at the back of its vehicle.

/// The channel and state of a node of a vehicle's own model that is a lamp of one of these: the
/// glow on the glass. Its name holds `_fwdhead`, `_fwdtail`, `_revhead` or `_revtail`, and two
/// characters after that are the state (`_fwdhead01` is 1); one is not read
/// (`cRailVehicle::InitNodeLightsAndNumberText` 0x180C0C2F0).
pub fn node(name: &str) -> Option<(usize, u8)> {
    const SUFFIXES: [&str; 4] = ["_fwdhead", "_fwdtail", "_revhead", "_revtail"];
    SUFFIXES.iter().enumerate().find_map(|(channel, suffix)| {
        let rest = &name[name.find(suffix)? + suffix.len()..];
        let digits = rest.get(..2).unwrap_or_default().chars();
        let state = digits
            .map_while(|c| c.to_digit(10))
            .fold(0, |state, digit| state * 10 + digit);
        Some((channel, state as u8))
    })
}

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
    fn lamp_nodes_are_told_by_their_names() {
        assert_eq!(node("light_fwdhead"), Some((0, 0)));
        assert_eq!(node("lights_fwdhead00"), Some((0, 0)));
        assert_eq!(node("lights_fwdhead01"), Some((0, 1)));
        assert_eq!(node("lights_revtail1"), Some((3, 0)));
        assert_eq!(node("lights_revhead2a"), Some((2, 2)));
        assert_eq!(node("fwd_headlight"), None);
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
}

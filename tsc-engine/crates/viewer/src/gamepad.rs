//! The gamepad: what its buttons and sticks ask for, by the game's own table for diesels and
//! electrics (spec: `hud.md`, "Gamepad"). Doing it is in `window/gamepad.rs`.

use gilrs::{Axis, Gilrs};

/// How far a stick goes before it counts, as Windows has it: the left and the right one.
const DEAD: [f32; 2] = [7849.0 / 32767.0, 8689.0 / 32767.0];
/// The same of a trigger.
const DEAD_TRIGGER: f32 = 30.0 / 255.0;
/// The steps the game counts a stick in.
const STEPS: f32 = 255.0;
/// How far the left stick goes across to change the HUD, and back before it can again, in steps.
const FLICK: [f32; 2] = [150.0, 50.0];

/// A button, by where it is on an Xbox controller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    Start,
    Back,
    LeftStick,
    LeftShoulder,
    RightShoulder,
    A,
    B,
    X,
    Y,
    Up,
    Down,
    Left,
    Right,
}

const BUTTONS: [(Button, gilrs::Button); 13] = [
    (Button::Start, gilrs::Button::Start),
    (Button::Back, gilrs::Button::Select),
    (Button::LeftStick, gilrs::Button::LeftThumb),
    (Button::LeftShoulder, gilrs::Button::LeftTrigger),
    (Button::RightShoulder, gilrs::Button::RightTrigger),
    (Button::A, gilrs::Button::South),
    (Button::B, gilrs::Button::East),
    (Button::X, gilrs::Button::West),
    (Button::Y, gilrs::Button::North),
    (Button::Up, gilrs::Button::DPadUp),
    (Button::Down, gilrs::Button::DPadDown),
    (Button::Left, gilrs::Button::DPadLeft),
    (Button::Right, gilrs::Button::DPadRight),
];

/// A control the gamepad works. Which of the vehicle's that is the drive knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PadControl {
    Regulator,
    Reverser,
    /// The brake in hand.
    Brake,
    /// The one with this number on the HUD.
    Numbered(u32),
}

/// What the gamepad asks for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Order {
    /// Moves a lever up (true) or down for as long as it is not let go.
    Hold(PadControl, bool),
    LetGo(PadControl),
    Toggle(PadControl),
    NextBrake,
    Pause,
    Map,
    Tasks,
    NextCamera,
    CloseMessage,
    /// More of the HUD, or less.
    Hud(bool),
}

/// What is pressed and how far the sticks are, as the gamepad has it: -1 to 1, up and right
/// positive, and 0 to 1 for the triggers.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct State {
    pub buttons: Vec<Button>,
    pub left: [f32; 2],
    pub right: [f32; 2],
    pub triggers: [f32; 2],
}

/// Turns what the gamepad says into orders.
#[derive(Debug, Default)]
pub struct Pad {
    old: State,
    /// The left stick was across and has not come back.
    flicked: bool,
}

/// A stick without its dead middle, the rest stretched back to -1 to 1 (`XInput_ApplyStickDeadZone`
/// 0x1806F1F50).
fn without_middle([x, y]: [f32; 2], dead: f32) -> [f32; 2] {
    let size = x.hypot(y);
    if size <= dead {
        return [0.0; 2];
    }
    let scale = (size.min(1.0) - dead) / (1.0 - dead) / size;
    [x * scale, y * scale]
}

/// Which way an axis is, in the game's whole steps: -1, 0 or 1.
fn way(value: f32) -> i8 {
    match (value * STEPS).trunc() {
        steps if steps > 0.0 => 1,
        steps if steps < 0.0 => -1,
        _ => 0,
    }
}

impl Pad {
    /// What is asked for now that the gamepad says `new`.
    pub fn orders(&mut self, new: State) -> Vec<Order> {
        use crate::hud::control::{AWS_RESET, GEAR_LEVER, HORN, WIPERS};
        let mut orders = Vec::new();
        let mut lever = |old: i8, now: i8, control| {
            if old != now {
                orders.push(match now {
                    0 => Order::LetGo(control),
                    now => Order::Hold(control, now > 0),
                });
            }
        };
        let old = &self.old;
        // The trigger goes up and the shoulder button over it down.
        let pull = |state: &State, side: usize, shoulder| {
            let trigger = (state.triggers[side] - DEAD_TRIGGER) / (1.0 - DEAD_TRIGGER);
            match way(trigger.max(0.0)) {
                0 if state.buttons.contains(&shoulder) => -1,
                way => way,
            }
        };
        for (side, shoulder, control) in [
            (0, Button::LeftShoulder, PadControl::Regulator),
            (1, Button::RightShoulder, PadControl::Brake),
        ] {
            let way = |state| pull(state, side, shoulder);
            lever(way(old), way(&new), control);
        }
        let upright = |state: &State| way(without_middle(state.left, DEAD[0])[1]);
        lever(upright(old), upright(&new), PadControl::Reverser);
        let gear = |state: &State| {
            let down = |button| i8::from(state.buttons.contains(&button));
            down(Button::Up) - down(Button::Down)
        };
        lever(gear(old), gear(&new), PadControl::Numbered(GEAR_LEVER));

        let across = without_middle(new.left, DEAD[0])[0] * STEPS;
        if across.abs() > FLICK[0] && !self.flicked {
            self.flicked = true;
            orders.push(Order::Hud(across > 0.0));
        } else if across.abs() < FLICK[1] {
            self.flicked = false;
        }

        for (button, _) in BUTTONS {
            let down = new.buttons.contains(&button);
            if down == old.buttons.contains(&button) {
                continue;
            }
            let numbered = PadControl::Numbered;
            orders.extend(match (button, down) {
                // These come back by themselves.
                (Button::LeftStick, _) => Some(Order::Hold(numbered(HORN), down)),
                (Button::A, _) => Some(Order::Hold(numbered(AWS_RESET), down)),
                (Button::Start, true) => Some(Order::Pause),
                (Button::Back, true) => Some(Order::Map),
                (Button::X, true) => Some(Order::Tasks),
                (Button::Y, true) => Some(Order::NextCamera),
                // The rest when they come up.
                (Button::B, false) => Some(Order::CloseMessage),
                (Button::Left, false) => Some(Order::Toggle(numbered(WIPERS))),
                (Button::Right, false) => Some(Order::NextBrake),
                _ => None,
            });
        }
        self.old = new;
        orders
    }

    /// How the right stick turns the camera, to the right and up, -1 to 1.
    pub fn turn(&self) -> [f32; 2] {
        without_middle(self.old.right, DEAD[1])
    }
}

/// The gamepads of the computer.
pub struct Gamepads {
    system: Gilrs,
}

impl Gamepads {
    /// `None` where the system has none to offer.
    pub fn open() -> Option<Self> {
        Gilrs::new()
            .map(|system| Self { system })
            .map_err(|error| eprintln!("no gamepads: {error}"))
            .ok()
    }

    /// What the gamepad used last says; nothing is pressed without one.
    pub fn read(&mut self) -> State {
        while self.system.next_event().is_some() {}
        // As the game, the first one there is.
        let Some((_, pad)) = self.system.gamepads().next() else {
            return State::default();
        };
        let pressed = BUTTONS.iter().filter(|(_, name)| pad.is_pressed(*name));
        let trigger = |name| pad.button_data(name).map_or(0.0, |data| data.value());
        State {
            buttons: pressed.map(|&(button, _)| button).collect(),
            left: [pad.value(Axis::LeftStickX), pad.value(Axis::LeftStickY)],
            right: [pad.value(Axis::RightStickX), pad.value(Axis::RightStickY)],
            triggers: [
                trigger(gilrs::Button::LeftTrigger2),
                trigger(gilrs::Button::RightTrigger2),
            ],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hud::control;

    fn with(buttons: &[Button]) -> State {
        State {
            buttons: buttons.to_vec(),
            ..State::default()
        }
    }

    #[test]
    fn a_lever_moves_for_as_long_as_its_trigger_is_pulled() {
        let mut pad = Pad::default();
        let pulled = |far| State {
            triggers: [far, 0.0],
            ..State::default()
        };
        // Resting a finger on it does nothing.
        assert_eq!(pad.orders(pulled(0.1)), []);
        let up = Order::Hold(PadControl::Regulator, true);
        assert_eq!(pad.orders(pulled(0.5)), [up]);
        assert_eq!(pad.orders(pulled(0.9)), []);
        let let_go = Order::LetGo(PadControl::Regulator);
        assert_eq!(pad.orders(State::default()), [let_go]);
        let down = Order::Hold(PadControl::Brake, false);
        assert_eq!(pad.orders(with(&[Button::RightShoulder])), [down]);
    }

    #[test]
    fn the_left_stick_has_the_reverser_and_the_hud() {
        let mut pad = Pad::default();
        let left = |x, y| State {
            left: [x, y],
            ..State::default()
        };
        assert_eq!(pad.orders(left(0.1, 0.2)), []);
        let back = Order::Hold(PadControl::Reverser, false);
        assert_eq!(pad.orders(left(0.0, -0.9)), [back]);
        let let_go = Order::LetGo(PadControl::Reverser);
        assert_eq!(pad.orders(left(1.0, 0.0)), [let_go, Order::Hud(true)]);
        // Once, until it has been back.
        assert_eq!(pad.orders(left(0.6, 0.0)), []);
        assert_eq!(pad.orders(left(1.0, 0.0)), []);
        assert_eq!(pad.orders(left(0.0, 0.0)), []);
        assert_eq!(pad.orders(left(-1.0, 0.0)), [Order::Hud(false)]);
    }

    #[test]
    fn some_buttons_act_when_they_come_up() {
        let mut pad = Pad::default();
        let wipers = PadControl::Numbered(control::WIPERS);
        assert_eq!(pad.orders(with(&[Button::Left])), []);
        assert_eq!(pad.orders(State::default()), [Order::Toggle(wipers)]);
        let horn = PadControl::Numbered(control::HORN);
        let pressed = pad.orders(with(&[Button::LeftStick, Button::Start]));
        assert_eq!(pressed, [Order::Pause, Order::Hold(horn, true)]);
        assert_eq!(pad.orders(State::default()), [Order::Hold(horn, false)]);
    }

    #[test]
    fn a_stick_starts_from_its_dead_middle() {
        assert_eq!(without_middle([0.2, 0.0], 0.25), [0.0; 2]);
        assert_eq!(without_middle([0.0, -1.0], 0.25), [0.0, -1.0]);
        let [x, y] = without_middle([0.625, 0.0], 0.25);
        assert!((x - 0.5).abs() < 1e-6 && y == 0.0);
    }
}

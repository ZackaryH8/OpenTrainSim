//! Working the cab with the mouse (spec: `cab-input.md`). Which node of the cab model the
//! mouse points at is found by the caller; this says what that does to the controls.
//!
//! Positions are shares of the window, 0 to 1 from its left and from its bottom.

use controls::{ControlSet, MAX_STEP};
use script::VehicleObject;
use world::{CabElement, Movement};

use crate::drive::LEVEL;

/// A drag over a twentieth of the window covers a control's whole range.
const DRAG_SCALE: f32 = 20.0;

pub struct CabInput {
    /// In blueprint order.
    elements: Vec<CabElement>,
    /// The element the mouse holds, by index, and where the mouse was last.
    held: Option<(usize, [f32; 2])>,
    /// The time step of the last controls update, seconds.
    step: f32,
}

impl CabInput {
    pub fn new(elements: Vec<CabElement>) -> Self {
        Self {
            elements,
            held: None,
            step: 0.0,
        }
    }

    /// The controls have been updated by `seconds`.
    pub fn step(&mut self, seconds: f64) {
        self.step = seconds.clamp(0.0, MAX_STEP) as f32;
    }

    pub fn grabbed(&self) -> bool {
        self.held.is_some()
    }

    /// Whether what the mouse holds follows it: a lever does, a button does not.
    pub fn dragging(&self) -> bool {
        self.held.is_some_and(|(index, _)| {
            let movement = self.elements[index].movement;
            !matches!(movement, Movement::PushButton | Movement::PushAndHold)
        })
    }

    /// The node of the cab model that works a control.
    pub fn node_of(&self, control: &str) -> Option<&str> {
        let mut elements = self.elements.iter();
        let element = elements.find(|e| e.control.eq_ignore_ascii_case(control))?;
        Some(&element.node)
    }

    /// Whether `node` is one of the cab's inputs.
    pub fn takes(&self, node: &str) -> bool {
        self.elements.iter().any(|element| element.node == node)
    }

    fn enabled(element: &CabElement, vehicle: &VehicleObject) -> bool {
        vehicle.controls.exists(&element.control)
            && vehicle.player_may_use(&element.control)
            && element.difficulty.usable_at(LEVEL)
    }

    /// The button goes down on `node`. Whether the node is one of the cab's inputs, so that
    /// the click goes no further.
    pub fn press(&mut self, node: Option<&str>, at: [f32; 2], vehicle: &mut VehicleObject) -> bool {
        let Some(node) = node else { return false };
        let mut matching = self
            .elements
            .iter()
            .enumerate()
            .filter(|(_, element)| element.node == node)
            .peekable();
        if matching.peek().is_none() {
            return false;
        }
        if let Some((index, element)) =
            matching.find(|(_, element)| Self::enabled(element, vehicle))
        {
            let name = &element.control;
            match element.movement {
                Movement::PushButton => {
                    vehicle.controls.toggle(name);
                    self.held = Some((index, at));
                }
                Movement::PushAndHold => {
                    if let Some(maximum) = vehicle.controls.maximum(name) {
                        vehicle.controls.set_target(name, maximum);
                    }
                    self.held = Some((index, at));
                }
                _ => {
                    vehicle.controls.stop(name);
                    self.held = Some((index, at));
                }
            }
        }
        true
    }

    /// The mouse moves with the button down. A lever's value is written directly, so no
    /// script hears of it through `OnControlValueChange`.
    pub fn drag(&mut self, at: [f32; 2], vehicle: &mut VehicleObject) {
        let Some((index, last)) = &mut self.held else {
            return;
        };
        let moved = [0, 1].map(|axis| DRAG_SCALE * (at[axis] - last[axis]));
        *last = at;
        let element = &self.elements[*index];
        if moved == [0.0; 2] || !Self::enabled(element, vehicle) {
            return;
        }
        let limit = (self.step * element.drag_speed).max(0.0);
        let [across, up] = moved.map(|d| d.clamp(-limit, limit));
        let shares = match element.movement {
            Movement::LeftRight => across,
            Movement::RightLeft => -across,
            Movement::UpDown => up,
            Movement::DownUp => -up,
            Movement::PushButton | Movement::PushAndHold => return,
        };
        let controls = &mut vehicle.controls;
        let name = &element.control;
        if let (Some(value), Some(minimum), Some(maximum)) = (
            controls.value(name),
            controls.minimum(name),
            controls.maximum(name),
        ) {
            controls.apply(name, value + shares * (maximum - minimum));
        }
    }

    /// The button comes up: the lever or button settles as when its key is let go, so one with
    /// `AutoRelease` springs back, and a push-and-hold button always does.
    pub fn release(&mut self, vehicle: &mut VehicleObject) {
        let Some((index, _)) = self.held.take() else {
            return;
        };
        let element = &self.elements[index];
        let name = &element.control;
        vehicle.controls.release(name);
        if element.movement == Movement::PushAndHold
            && let Some(minimum) = vehicle.controls.minimum(name)
        {
            vehicle.controls.set_target(name, minimum);
        }
    }

    /// The tooltip for `node`, whether or not the control may be moved now.
    pub fn hover(&self, node: &str, controls: &ControlSet) -> Option<&str> {
        let element = self
            .elements
            .iter()
            .find(|element| element.node == node && controls.exists(&element.control))?;
        Some(element.hover.as_str()).filter(|text| !text.is_empty())
    }
}

#[cfg(test)]
mod tests {
    use script::{Object, Value};

    use controls::{Difficulty, Lever, Notches, Setting};

    use super::*;

    fn element(control: &str, movement: Movement) -> CabElement {
        CabElement {
            control: control.to_owned(),
            node: control.to_lowercase(),
            movement,
            drag_speed: 2.0,
            difficulty: Difficulty::Expert,
            hover: format!("The {control}"),
        }
    }

    fn button(auto_release: bool) -> Lever {
        Lever {
            button: true,
            auto_release,
            ..lever(Notches::None)
        }
    }

    fn lever(notches: Notches) -> Lever {
        Lever {
            difficulty: Difficulty::StopGo,
            speed: 1.0,
            rest_in_notch: !matches!(notches, Notches::None),
            notches,
            button: false,
            auto_release: false,
        }
    }

    fn vehicle() -> VehicleObject {
        VehicleObject::new(ControlSet::new(vec![
            Setting::new("Throttle", 0.0, 1.0, 0.0)
                .with_lever(lever(Notches::Listed(vec![0.0, 0.5, 1.0]))),
            Setting::new("Door", 0.0, 1.0, 0.0).with_lever(button(false)),
            Setting::new("Reset", 0.0, 1.0, 0.0).with_lever(button(true)),
            Setting::new("Horn", 0.0, 1.0, 0.0).with_lever(lever(Notches::None)),
        ]))
    }

    fn input(movement: Movement) -> CabInput {
        let mut input = CabInput::new(vec![
            element("Throttle", movement),
            element("Door", Movement::PushButton),
            element("Reset", Movement::PushButton),
            element("Horn", Movement::PushAndHold),
        ]);
        input.step(0.05);
        input
    }

    fn value(vehicle: &VehicleObject, name: &str) -> f32 {
        vehicle.controls.value(name).unwrap()
    }

    #[test]
    fn a_drag_is_scaled_limited_and_follows_the_movement_type() {
        for (movement, to, expected) in [
            (Movement::UpDown, [0.5, 0.502], 0.54),
            (Movement::DownUp, [0.5, 0.498], 0.54),
            (Movement::LeftRight, [0.502, 0.5], 0.54),
            (Movement::RightLeft, [0.498, 0.5], 0.54),
            // The limit: 0.05 s at 2 ranges a second.
            (Movement::UpDown, [0.5, 0.9], 0.6),
        ] {
            let (mut input, mut vehicle) = (input(movement), vehicle());
            vehicle.controls.set_value("Throttle", 0.5);
            assert!(input.press(Some("throttle"), [0.5; 2], &mut vehicle));
            input.drag(to, &mut vehicle);
            let got = value(&vehicle, "Throttle");
            assert!((got - expected).abs() < 1e-5, "{movement:?} {got}");
            assert!(!vehicle.controls.moving("Throttle"));
        }
    }

    #[test]
    fn letting_go_of_a_lever_settles_it_in_a_notch() {
        let (mut input, mut vehicle) = (input(Movement::UpDown), vehicle());
        vehicle.controls.set_value("Throttle", 0.0);
        vehicle.controls.update(0.05);
        // A movement under way stops when the lever is grabbed.
        vehicle.controls.set_target("Throttle", 1.0);
        input.press(Some("throttle"), [0.5; 2], &mut vehicle);
        assert!(!vehicle.controls.moving("Throttle"));
        input.drag([0.5, 0.504], &mut vehicle);
        assert!(input.dragging());
        input.release(&mut vehicle);
        assert!(!input.grabbed());
        assert_eq!(vehicle.controls.target("Throttle"), Some(0.0));
        vehicle.controls.update(0.05);
        assert!((value(&vehicle, "Throttle") - 0.03).abs() < 1e-5);
    }

    #[test]
    fn nothing_moves_before_the_first_update() {
        let (mut input, mut vehicle) = (input(Movement::UpDown), vehicle());
        input.step(0.0);
        input.press(Some("throttle"), [0.5; 2], &mut vehicle);
        input.drag([0.5, 0.9], &mut vehicle);
        assert_eq!(value(&vehicle, "Throttle"), 0.0);
    }

    #[test]
    fn buttons_toggle_or_spring_back() {
        let (mut input, mut vehicle) = (input(Movement::UpDown), vehicle());
        assert!(input.press(Some("door"), [0.5; 2], &mut vehicle));
        assert_eq!(vehicle.controls.target("Door"), Some(1.0));
        // Let go on its way, it still gets there.
        input.release(&mut vehicle);
        assert!(!input.grabbed());
        assert_eq!(vehicle.controls.target("Door"), Some(1.0));
        vehicle.controls.set_value("Door", 1.0);
        input.press(Some("door"), [0.5; 2], &mut vehicle);
        assert_eq!(vehicle.controls.target("Door"), Some(0.0));
        input.release(&mut vehicle);

        // Every click of one that springs back presses it.
        for _ in 0..2 {
            input.press(Some("reset"), [0.5; 2], &mut vehicle);
            assert_eq!(vehicle.controls.target("Reset"), Some(1.0));
            vehicle.controls.set_value("Reset", 1.0);
            input.release(&mut vehicle);
            assert_eq!(vehicle.controls.target("Reset"), Some(0.0));
            vehicle.controls.set_value("Reset", 0.0);
        }

        input.press(Some("horn"), [0.5; 2], &mut vehicle);
        assert!(input.grabbed() && !input.dragging());
        assert_eq!(vehicle.controls.target("Horn"), Some(1.0));
        input.release(&mut vehicle);
        assert_eq!(vehicle.controls.target("Horn"), Some(0.0));
    }

    fn lock(vehicle: &mut VehicleObject, locked: bool) {
        let locked = f32::from(u8::from(locked));
        let args = [Value::str("Throttle"), Value::Num(0.0), Value::Num(locked)];
        vehicle.call("", "LockControl", &args);
    }

    #[test]
    fn a_locked_control_is_named_but_not_grabbed() {
        let (mut input, mut vehicle) = (input(Movement::UpDown), vehicle());
        lock(&mut vehicle, true);
        // Still the cab's click.
        assert!(input.press(Some("throttle"), [0.5; 2], &mut vehicle));
        assert!(!input.grabbed());
        assert_eq!(
            input.hover("throttle", &vehicle.controls),
            Some("The Throttle")
        );
        // Locked in mid-drag: it stays held and stops moving.
        lock(&mut vehicle, false);
        input.press(Some("throttle"), [0.5; 2], &mut vehicle);
        lock(&mut vehicle, true);
        input.drag([0.5, 0.9], &mut vehicle);
        assert!(input.grabbed());
        assert_eq!(value(&vehicle, "Throttle"), 0.0);
    }

    #[test]
    fn the_first_enabled_element_of_a_node_is_used() {
        let mut simple = element("Door", Movement::PushButton);
        simple.difficulty = Difficulty::StopGoOnly;
        simple.node = "handle".to_owned();
        let mut expert = element("Horn", Movement::PushButton);
        expert.node = "handle".to_owned();
        let mut input = CabInput::new(vec![simple, expert]);
        let mut vehicle = vehicle();
        input.press(Some("handle"), [0.5; 2], &mut vehicle);
        assert_eq!(vehicle.controls.target("Door"), Some(0.0));
        assert_eq!(vehicle.controls.target("Horn"), Some(1.0));
        // Names are matched exactly, and other nodes belong to the world.
        assert!(!input.press(Some("Handle"), [0.5; 2], &mut vehicle));
        assert!(!input.press(None, [0.5; 2], &mut vehicle));
    }
}

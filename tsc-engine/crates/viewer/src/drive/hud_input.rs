//! The HUD's levers and buttons: which control each works, and what the mouse does to it (spec:
//! `controls.md`, "The HUD").

use super::*;
use crate::hud_mouse::{HudLever, HudSwitch};

/// The places of the lights button, one after another.
const LIGHTS: u8 = 3;

/// The first of `names` that the vehicle has: a scripted vehicle's own lever goes before the
/// control the physics reads, which its script writes (`ResolveVirtualControlName`).
fn first_of(controls: &ControlSet, names: &[&'static str]) -> Option<&'static str> {
    names.iter().copied().find(|name| controls.exists(name))
}

/// The control a lever of the HUD shows and moves. With `combined`, one lever does power and brake.
fn lever_control(controls: &ControlSet, lever: HudLever, combined: bool) -> Option<&'static str> {
    let names: &[_] = match lever {
        HudLever::Power if combined => &["VirtualThrottleAndBrake", "ThrottleAndBrake"],
        HudLever::Power => &["VirtualThrottle", "Regulator", "CombinedThrottleBrake"],
        HudLever::Reverser => &["UserVirtualReverser", "Reverser"],
        HudLever::Brake if combined => &[],
        HudLever::Brake => &["VirtualBrake", "M8Brake", "TrainBrakeControl"],
    };
    first_of(controls, names)
}

fn switch_control(controls: &ControlSet, switch: HudSwitch) -> Option<&'static str> {
    let names = match switch {
        HudSwitch::EmergencyBrake => ["VirtualEmergencyBrake", "EmergencyBrake"],
        HudSwitch::Wipers => ["VirtualWipers", "Wipers"],
        HudSwitch::Lights => ["VirtualHeadlights", "Headlights"],
        HudSwitch::Sander => ["VirtualSander", "Sander"],
        HudSwitch::Horn => ["VirtualHorn", "Horn"],
        HudSwitch::Bell => ["VirtualBell", "Bell"],
    };
    first_of(controls, &names)
}

/// Where the lights go from `value` at the next click: round their places, evenly over the range.
// ASSUMPTION(Q125): the button's three pictures are the ends and the middle of the range.
fn next_light(value: f32, minimum: f32, maximum: f32) -> f32 {
    let steps = f32::from(LIGHTS - 1);
    let range = maximum - minimum;
    if range <= 0.0 {
        return minimum;
    }
    let place = ((value - minimum) / range * steps).round();
    let next = if place >= steps { 0.0 } else { place + 1.0 };
    minimum + range * next / steps
}

impl Drive {
    /// The control a lever of the HUD shows and moves.
    pub(super) fn hud_control(&self, lever: HudLever) -> Option<&'static str> {
        let combined = self.power == Some("ThrottleAndBrake");
        lever_control(&self.controls(), lever, combined)
    }

    /// Puts a lever of the HUD at `share` of its range. Scripts hear of it, unlike of a drag in
    /// the cab.
    pub fn hud_drag(&mut self, lever: HudLever, share: f32) {
        let Some(name) = self.hud_control(lever) else {
            return;
        };
        if !self.vehicle.borrow().player_may_use(name) {
            return;
        }
        let mut controls = self.controls_mut();
        if let (Some(minimum), Some(maximum)) = (controls.minimum(name), controls.maximum(name)) {
            controls.place(name, minimum + (maximum - minimum) * share);
        }
    }

    /// Lets go of a lever of the HUD: it settles as when its key is let go.
    pub fn hud_release(&mut self, lever: HudLever) {
        if let Some(name) = self.hud_control(lever)
            && self.vehicle.borrow().player_may_use(name)
        {
            self.controls_mut().release(name);
        }
    }

    /// A button of the HUD goes down or comes up. The horn sounds while it is held, the emergency
    /// brake only goes on, and the others change over at each click.
    pub fn hud_switch(&mut self, switch: HudSwitch, pressed: bool) {
        let Some(name) = switch_control(&self.controls(), switch) else {
            return;
        };
        if !self.vehicle.borrow().player_may_use(name) {
            return;
        }
        let mut controls = self.controls_mut();
        let (Some(value), Some(minimum), Some(maximum)) = (
            controls.target(name),
            controls.minimum(name),
            controls.maximum(name),
        ) else {
            return;
        };
        match (switch, pressed) {
            (HudSwitch::Horn, true) | (HudSwitch::EmergencyBrake, true) => {
                controls.set_target(name, maximum);
            }
            (HudSwitch::Horn, false) => controls.set_target(name, minimum),
            (HudSwitch::Lights, true) => {
                controls.set_target(name, next_light(value, minimum, maximum));
            }
            (_, true) => controls.toggle(name),
            (_, false) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use controls::Setting;

    use super::*;

    fn controls(names: &[&str]) -> ControlSet {
        let setting = |name: &&str| Setting::new(name, 0.0, 1.0, 0.0);
        ControlSet::new(names.iter().map(setting).collect())
    }

    #[test]
    fn a_scripted_vehicles_own_levers_go_first() {
        let plain = controls(&["Regulator", "TrainBrakeControl", "Reverser"]);
        let of = |controls: &ControlSet, lever| lever_control(controls, lever, false);
        assert_eq!(of(&plain, HudLever::Power), Some("Regulator"));
        assert_eq!(of(&plain, HudLever::Brake), Some("TrainBrakeControl"));
        assert_eq!(of(&plain, HudLever::Reverser), Some("Reverser"));
        let scripted = controls(&[
            "Regulator",
            "VirtualThrottle",
            "TrainBrakeControl",
            "M8Brake",
            "VirtualBrake",
            "Reverser",
            // The game does not take this one for the reverser.
            "VirtualReverser",
        ]);
        assert_eq!(of(&scripted, HudLever::Power), Some("VirtualThrottle"));
        assert_eq!(of(&scripted, HudLever::Brake), Some("VirtualBrake"));
        assert_eq!(of(&scripted, HudLever::Reverser), Some("Reverser"));
    }

    #[test]
    fn a_combined_lever_has_no_brake_beside_it() {
        let controls = controls(&["ThrottleAndBrake", "Regulator", "TrainBrakeControl"]);
        let of = |lever| lever_control(&controls, lever, true);
        assert_eq!(of(HudLever::Power), Some("ThrottleAndBrake"));
        assert_eq!(of(HudLever::Brake), None);
    }

    #[test]
    fn the_lights_go_round_their_places() {
        assert_eq!(next_light(0.0, 0.0, 2.0), 1.0);
        assert_eq!(next_light(1.0, 0.0, 2.0), 2.0);
        assert_eq!(next_light(2.0, 0.0, 2.0), 0.0);
        assert_eq!(next_light(-1.0, -1.0, 1.0), 0.0);
    }
}

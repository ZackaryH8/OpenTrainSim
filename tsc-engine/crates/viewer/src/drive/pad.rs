//! The gamepad's hold on the train's levers (spec: `hud.md`, "Gamepad").

use super::*;
use crate::gamepad::PadControl;
use crate::hud::control;

/// Which of the vehicle's controls `wanted` is, with the brake numbered `hand` in hand, and whether
/// it goes the other way (`ResolveActionControl` 0x180F03380). `named` finds what the HUD has by a
/// number.
fn resolve(
    controls: &ControlSet,
    wanted: PadControl,
    hand: u32,
    named: impl Fn(u32) -> Option<String>,
) -> Option<(String, bool)> {
    const COMBINED: &str = "ThrottleAndBrake";
    let first = |names: &[&'static str]| {
        let found = names.iter().find(|name| controls.exists(name))?;
        Some((*found).to_owned())
    };
    match wanted {
        PadControl::Regulator => first(&["VirtualThrottle", COMBINED, "Regulator"]),
        PadControl::Reverser => named(control::REVERSER),
        PadControl::Brake if hand == control::TRAIN_BRAKE => {
            let name = first(&["VirtualBrake", "M8Brake", COMBINED, "TrainBrakeControl"])?;
            // The one lever brakes at its lower end.
            let down = name == COMBINED;
            return Some((name, down));
        }
        PadControl::Brake => named(hand),
        PadControl::Numbered(id) => named(id),
    }
    .map(|name| (name, false))
}

impl Drive {
    /// The control the gamepad works, if the player may, and whether it goes the other way.
    fn pad_control(&self, wanted: PadControl) -> Option<(String, bool)> {
        let board = &self.desk.board;
        let named = |id| board.name(id).map(str::to_owned);
        let (name, turned) = resolve(&self.controls(), wanted, board.hand, named)?;
        let may = self.vehicle.borrow().player_may_use(&name);
        may.then_some((name, turned))
    }

    /// Moves a lever up or down until it is let go.
    pub fn pad_hold(&mut self, control: PadControl, up: bool) {
        if let Some((name, turned)) = self.pad_control(control) {
            let towards = if up == turned { -1.0 } else { 1.0 };
            self.controls_mut().hold(&name, towards);
        }
    }

    pub fn pad_let_go(&mut self, control: PadControl) {
        if let Some((name, _)) = self.pad_control(control) {
            self.controls_mut().release(&name);
        }
    }

    pub fn pad_toggle(&mut self, control: PadControl) {
        if let Some((name, _)) = self.pad_control(control) {
            self.controls_mut().toggle(&name);
        }
    }
}

#[cfg(test)]
mod tests {
    use controls::Setting;

    use super::*;

    fn of(names: &[&str], wanted: PadControl, hand: u32) -> Option<(String, bool)> {
        let setting = |name: &&str| Setting::new(name, 0.0, 1.0, 0.0);
        let controls = ControlSet::new(names.iter().map(setting).collect());
        let numbers = control::of_vehicle(&controls, false);
        resolve(&controls, wanted, hand, |id| {
            let found = numbers.iter().find(|(own, _)| *own == id);
            found.map(|(_, name)| name.clone())
        })
    }

    #[test]
    fn one_lever_for_both_is_pulled_down_to_brake() {
        let names = [
            "ThrottleAndBrake",
            "TrainBrakeControl",
            "EngineBrakeControl",
        ];
        let lever = |turned| Some(("ThrottleAndBrake".to_owned(), turned));
        let train = control::TRAIN_BRAKE;
        assert_eq!(of(&names, PadControl::Regulator, train), lever(false));
        assert_eq!(of(&names, PadControl::Brake, train), lever(true));
        assert_eq!(
            of(&names, PadControl::Brake, control::ENGINE_BRAKE),
            Some(("EngineBrakeControl".to_owned(), false))
        );
    }

    #[test]
    fn a_vehicles_own_levers_go_first() {
        let names = [
            "Regulator",
            "VirtualThrottle",
            "VirtualBrake",
            "TrainBrakeControl",
            "Horn",
            "VirtualHorn",
        ];
        let train = control::TRAIN_BRAKE;
        let name = |wanted| of(&names, wanted, train).map(|(name, _)| name);
        assert_eq!(
            name(PadControl::Regulator).as_deref(),
            Some("VirtualThrottle")
        );
        assert_eq!(name(PadControl::Brake).as_deref(), Some("VirtualBrake"));
        let horn = PadControl::Numbered(control::HORN);
        assert_eq!(name(horn).as_deref(), Some("VirtualHorn"));
        assert_eq!(name(PadControl::Reverser), None);
    }
}

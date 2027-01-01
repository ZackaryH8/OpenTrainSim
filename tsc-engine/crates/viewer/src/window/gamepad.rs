//! The gamepad in the window: does what it asks for.

use super::{Mode, View};
use crate::gamepad::{Order, State};
use crate::ui::Screen;

/// How fast the right stick turns the camera at its edge, as mouse units a second.
// ASSUMPTION(Q156): the game's own rate was not read.
const TURN: f32 = 600.0;

impl View {
    /// Reads the gamepad and does what it asks for.
    pub(super) fn run_gamepad(&mut self, seconds: f64) {
        let Some(gamepads) = &mut self.gamepads else {
            return;
        };
        // It reports to every window, and only the one in front may listen.
        let state = if self.window.has_focus() {
            gamepads.read()
        } else {
            State::default()
        };
        let orders = self.pad.orders(state);
        for order in orders {
            self.follow_order(order);
        }
        let [x, y] = self.pad.turn();
        if (x, y) != (0.0, 0.0) && self.ui.screen == Screen::Closed && !self.map_open() {
            let far = TURN * seconds as f32;
            self.rig.look(x * far, -y * far, false);
            self.dirty = true;
        }
    }

    fn follow_order(&mut self, order: Order) {
        self.dirty = true;
        if self.ui.screen != Screen::Closed {
            // A lever let go over the menu is let go; nothing else gets through.
            match order {
                Order::Pause if self.ui.screen == Screen::Pause => self.ui.screen = Screen::Closed,
                Order::LetGo(control) => {
                    if let Some(drive) = self.content.drive_mut() {
                        drive.pad_let_go(control);
                    }
                }
                _ => {}
            }
            return;
        }
        match order {
            Order::Pause => return self.open_ui(Screen::Pause),
            Order::CloseMessage => {
                if let Some(route) = self.content.route_mut() {
                    route.close_message();
                }
                return;
            }
            _ if self.is_locked() => return,
            Order::Map => return self.toggle_map(),
            Order::Tasks => return self.toggle_tasks(),
            Order::NextCamera => return self.rig.cycle(),
            Order::Hud(more) => {
                self.ui.settings.hud = Mode::next(self.ui.settings.hud, more);
                return self.ui.settings.save();
            }
            _ => {}
        }
        let Some(drive) = self.content.drive_mut() else {
            return;
        };
        match order {
            Order::Hold(control, up) => drive.pad_hold(control, up),
            Order::LetGo(control) => drive.pad_let_go(control),
            Order::Toggle(control) => drive.pad_toggle(control),
            Order::NextBrake => drive.take_brake(None),
            _ => {}
        }
    }
}

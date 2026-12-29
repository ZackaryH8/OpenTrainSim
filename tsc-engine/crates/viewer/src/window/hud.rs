//! The mouse on the driver's HUD.

use super::{Shape, View};
use crate::hud_mouse::{self, HudLever, HudSwitch, Slider, Spot};
use crate::ui::{Screen, Ui};

/// What the mouse holds of the HUD.
#[derive(Debug, Clone, Copy)]
pub(super) enum Held {
    Lever(HudLever, Slider),
    Switch(HudSwitch),
}

impl View {
    /// What of the HUD the pointer is on.
    fn hud_at(&mut self) -> Option<Spot> {
        if self.ui.screen != Screen::Closed || self.map_open() {
            return None;
        }
        let situation = self.content.situation()?;
        let size = (self.config.width, self.config.height);
        let at = self.pointer.map(|at| at as f32);
        let mode = self.ui.settings.hud;
        if self.hud.is_some() && self.ui.settings.classic_hud {
            hud_mouse::on_pictures(size, mode, &situation, at)
        } else {
            hud_mouse::on_dash(size, Ui::hud_scale(size.1), mode, &situation, at)
        }
    }

    /// The left button goes down. False if the pointer is not on the HUD.
    pub(super) fn press_hud(&mut self) -> bool {
        let Some(spot) = self.hud_at() else {
            return false;
        };
        match spot {
            Spot::Lever(lever, slider) => {
                self.hud_held = Some(Held::Lever(lever, slider));
                self.cursors.show(&self.window, Shape::Closed);
                self.drag_hud();
            }
            Spot::Direction(share) => {
                if let Some(drive) = self.content.drive_mut() {
                    drive.hud_drag(HudLever::Reverser, share);
                }
            }
            Spot::Switch(switch) => {
                self.hud_held = Some(Held::Switch(switch));
                if let Some(drive) = self.content.drive_mut() {
                    drive.hud_switch(switch, true);
                }
            }
            Spot::Camera(view) => self.rig.select(view),
            Spot::Tasks => self.toggle_tasks(),
            Spot::Pause => self.open_ui(Screen::Pause),
            Spot::Panel => {}
        }
        true
    }

    /// The pointer has moved. False if the HUD is not concerned.
    pub(super) fn point_hud(&mut self) -> bool {
        if self.hud_held.is_some() {
            self.drag_hud();
            return true;
        }
        let shape = match self.hud_at() {
            None => return false,
            Some(Spot::Lever(..)) => Shape::Open,
            Some(_) => Shape::Arrow,
        };
        self.tooltip = None;
        self.cursors.show(&self.window, shape);
        true
    }

    fn drag_hud(&mut self) {
        if let Some(Held::Lever(lever, slider)) = self.hud_held
            && let Some(drive) = self.content.drive_mut()
        {
            drive.hud_drag(lever, slider.share(self.pointer[1] as f32));
        }
    }

    /// Lets go of what the mouse holds of the HUD.
    pub(super) fn release_hud(&mut self) {
        let Some(held) = self.hud_held.take() else {
            return;
        };
        self.cursors.show(&self.window, Shape::Arrow);
        if let Some(drive) = self.content.drive_mut() {
            match held {
                Held::Lever(lever, _) => drive.hud_release(lever),
                Held::Switch(switch) => drive.hud_switch(switch, false),
            }
        }
    }
}

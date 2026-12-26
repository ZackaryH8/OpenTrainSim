//! The mouse on the couplings of trains, and on the HUD's train while the player uncouples.

use super::View;
use crate::dash;
use crate::hud::Mode;
use crate::route::CouplingPick;
use crate::ui::{Screen, Ui};

impl View {
    /// Whether the train on our HUD is there to click.
    pub(super) fn shows_train(&self) -> bool {
        self.ui.settings.hud == Mode::Full && !self.ui.settings.classic_hud
    }

    /// What a click where the pointer is would couple or uncouple.
    pub(super) fn coupling_at(&mut self) -> Option<CouplingPick> {
        if self.ui.screen != Screen::Closed || self.on_tasks() {
            return None;
        }
        let size = (self.config.width, self.config.height);
        let pointer = [self.pointer[0] as f32, self.pointer[1] as f32];
        if self.shows_train()
            && let Some(situation) = self.content.situation().filter(|s| s.uncoupling)
        {
            let cut = dash::cut_at(size, Ui::hud_scale(size.1), &situation, pointer);
            if let Some(cut) = cut {
                return Some(CouplingPick::Uncouple(cut));
            }
        }
        // From the driver's seat the mouse is the cab's.
        if self.works_cab() {
            return None;
        }
        let (at, aspect) = self.pointer_at();
        let route = self.content.route_mut()?;
        route.pick_coupling(&self.camera, at, aspect)
    }

    /// Couples or uncouples where the pointer is. False if there is nothing there to work.
    pub(super) fn click_coupling(&mut self) -> bool {
        let Some(pick) = self.coupling_at() else {
            return false;
        };
        if let Some(route) = self.content.route_mut() {
            route.work_coupling(pick);
        }
        true
    }
}

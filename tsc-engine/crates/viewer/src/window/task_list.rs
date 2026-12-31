//! The task list in the window: when it opens, and the mouse on it.

use winit::event::MouseButton;

use super::{Seen, View};
use crate::task_list::{Reply, TaskList, WIDTH};
use crate::ui::{Screen, Ui};

impl View {
    /// Whether the task list shows: the map and the menus hide it until they close.
    pub(super) fn tasks_shown(&self) -> bool {
        self.ui.screen == Screen::Closed
            && !self.map_open()
            && self.tasks.as_ref().is_some_and(TaskList::is_open)
    }

    /// Whether the mouse is the task list's, not the cab's or the camera's.
    pub(super) fn on_tasks(&self) -> bool {
        self.tasks_shown() && self.tasks.as_ref().is_some_and(TaskList::covers)
    }

    /// The game's key for the task list: opens or closes it.
    pub(super) fn toggle_tasks(&mut self) {
        if self.map_open() {
            return;
        }
        let Some(route) = self.content.route_mut() else {
            return;
        };
        if route.about().is_none() || route.on_map().is_none() {
            return;
        }
        let game = route.game_folder();
        let tasks = self
            .tasks
            .get_or_insert_with(|| TaskList::new(game, &mut self.overlay, &self.renderer));
        tasks.toggle();
        tasks.point(self.pointer);
        // Closing puts the card back on the current stop, as it does the game's sign.
        if !tasks.is_open() {
            route.pick_task(None);
        }
        self.tooltip = None;
    }

    pub(super) fn run_tasks(&mut self, seconds: f64) {
        if !self.tasks_shown() {
            if let Some(tasks) = &mut self.tasks {
                tasks.hide();
            }
            return;
        }
        let (Some(tasks), Some(route)) = (&mut self.tasks, self.content.route_mut()) else {
            return;
        };
        if route
            .on_map()
            .is_some_and(|live| tasks.update(seconds, &live))
        {
            route.pick_task(None);
        }
        if tasks.wants_offers() {
            tasks.set_offers(route.offers());
        }
    }

    pub(super) fn draw_tasks(&mut self) {
        if !self.tasks_shown() {
            return;
        }
        let classic = self.ui.settings.classic_hud;
        if classic {
            self.draw_target();
        }
        let size = (self.config.width, self.config.height);
        if let Some(tasks) = &mut self.tasks
            && let Some(about) = self.content.route_mut().and_then(|route| route.about())
        {
            let scale = Ui::hud_scale(size.1);
            if classic {
                tasks.draw(&mut self.overlay, &about, size, scale);
            } else {
                tasks.draw_modern(&mut self.overlay, &about, size, scale);
            }
        }
        // It shows through the game's window, but would not through ours.
        if !classic {
            self.draw_target();
        }
    }

    /// Draws the sign over the place of the row selected, which only shows with the task list.
    fn draw_target(&mut self) {
        let size = (self.config.width, self.config.height);
        let sign = self.content.route_mut().and_then(|of| of.target_sign());
        if let (Some(tasks), Some(sign)) = (&self.tasks, sign) {
            let scale = Ui::hud_scale(size.1);
            tasks.draw_sign(&mut self.overlay, &sign, &self.camera, size, scale);
        }
    }

    /// Pixels at the left edge that the task list takes.
    pub(super) fn beside_tasks(&self) -> f32 {
        if self.tasks_shown() {
            WIDTH * Ui::hud_scale(self.config.height)
        } else {
            0.0
        }
    }

    /// A button of the mouse. True if it was the task list's.
    pub(super) fn click_tasks(&mut self, button: MouseButton, pressed: bool) -> bool {
        if !pressed {
            if let Some(tasks) = &mut self.tasks {
                tasks.release();
            }
            // The cab and the camera may be waiting for it.
            return false;
        }
        if !self.on_tasks() {
            return false;
        }
        let Some(tasks) = &mut self.tasks else {
            return false;
        };
        let reply = (button == MouseButton::Left)
            .then(|| tasks.press())
            .flatten();
        match (reply, self.content.route_mut()) {
            (Some(Reply::Close), _) => self.toggle_tasks(),
            (Some(Reply::Pick(target)), Some(route)) => route.pick_task(Some(target)),
            (Some(Reply::Play(message)), Some(route)) => route.play_again(message),
            (Some(Reply::Do(action)), Some(route)) => {
                if let Some(said) = route.act(action) {
                    println!("{said}");
                }
                // With no train on the HUD to click, the couplings themselves are looked at.
                if route.is_uncoupling() && !self.shows_train() {
                    self.rig.select(Seen::Coupling);
                }
            }
            _ => {}
        }
        true
    }
}

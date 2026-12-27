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
        self.tooltip = None;
    }

    pub(super) fn run_tasks(&mut self, seconds: f64) {
        if !self.tasks_shown() {
            return;
        }
        let (Some(tasks), Some(route)) = (&mut self.tasks, self.content.route_mut()) else {
            return;
        };
        if let Some(live) = route.on_map() {
            tasks.update(seconds, &live);
        }
        if tasks.wants_offers() {
            tasks.set_offers(route.offers());
        }
    }

    pub(super) fn draw_tasks(&mut self) {
        if !self.tasks_shown() {
            return;
        }
        let size = (self.config.width, self.config.height);
        if let Some(tasks) = &mut self.tasks
            && let Some(about) = self.content.route_mut().and_then(|route| route.about())
        {
            tasks.draw(&mut self.overlay, &about, size, Ui::hud_scale(size.1));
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
            (Some(Reply::Close), _) => tasks.toggle(),
            (Some(Reply::Pick(target)), Some(route)) => route.pick_task(target),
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

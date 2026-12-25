//! The route map in the window: when it opens, and the input it takes while it is open.

use winit::event::MouseButton;

use super::{Shape, View};
use crate::route_map::{Click, Pointer, Reply};

impl View {
    pub(super) fn map_open(&self) -> bool {
        self.map.as_ref().is_some_and(|map| map.is_open())
    }

    fn size(&self) -> (u32, u32) {
        (self.config.width, self.config.height)
    }

    /// The game's key for the map: opens or closes it.
    pub(super) fn toggle_map(&mut self) {
        if self.map_open() {
            self.close_map();
            return;
        }
        let size = self.size();
        let Some(route) = self.content.route_mut() else {
            return;
        };
        if route.on_map().is_none() {
            return;
        }
        if self.map.is_none() {
            self.map = route.load_map(&mut self.overlay, &self.renderer);
        }
        let (Some(map), Some(live)) = (&mut self.map, route.on_map()) else {
            return;
        };
        map.open(&live, size);
        map.point(self.pointer, size);
        self.looking = false;
        self.tooltip = None;
        self.release_cab();
    }

    pub(super) fn close_map(&mut self) {
        if let Some(map) = &mut self.map {
            map.close();
        }
        self.cursors.show(&self.window, Shape::Arrow);
    }

    /// Moves the open map on, and gives the pointer its shape.
    pub(super) fn run_map(&mut self, seconds: f64) {
        let (size, control) = (self.size(), self.held().ctrl);
        let Some(map) = self.map.as_mut().filter(|map| map.is_open()) else {
            return;
        };
        let Some(live) = self.content.route_mut().and_then(|route| route.on_map()) else {
            return;
        };
        map.update(seconds, &live, size);
        let shape = match map.pointer(control, size, &live) {
            Pointer::Arrow => Shape::Arrow,
            Pointer::Lever => Shape::Lever,
            Pointer::Cross => Shape::Cross,
        };
        self.cursors.show(&self.window, shape);
    }

    /// Draws the map if it is open.
    pub(super) fn draw_map(&mut self) {
        let size = self.size();
        if let Some(map) = self.map.as_ref().filter(|map| map.is_open())
            && let Some(live) = self.content.route_mut().and_then(|route| route.on_map())
        {
            map.draw(&mut self.overlay, &live, size);
        }
    }

    pub(super) fn click_map(&mut self, button: MouseButton, pressed: bool) {
        let click = match button {
            MouseButton::Left => Click::Left,
            MouseButton::Right => Click::Right,
            _ => return,
        };
        let (size, control) = (self.size(), self.held().ctrl);
        let Some(map) = &mut self.map else { return };
        let Some(route) = self.content.route_mut() else {
            return;
        };
        let Some(live) = route.on_map() else { return };
        if pressed {
            map.press(click, size, &live);
            return;
        }
        match map.release(click, control, size, &live) {
            Some(Reply::Switch(junction)) => route.switch_points(junction),
            Some(Reply::Close) => self.close_map(),
            None => {}
        }
    }

    pub(super) fn point_map(&mut self) {
        let size = self.size();
        if let Some(map) = &mut self.map {
            map.point(self.pointer, size);
        }
    }
}

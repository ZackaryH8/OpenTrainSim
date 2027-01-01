//! Gives up some of what is drawn when the GPU gets full, and mends what did not fit.

use gpu_memory::Reading;

use super::*;

impl RouteView {
    /// Looks now and then whether the GPU gets too full, and gives something up if so. Returns
    /// whether something did not fit.
    pub(super) fn keep_within(&mut self, renderer: &mut Renderer) -> bool {
        let refusals = renderer.uploader().refusals();
        let refused = refusals != self.refusals;
        let used = renderer.memory_used();
        // Metal does not count what is ours, and is quick to ask for all there is.
        let used = used.or_else(|| Some(self.gauge.read()?.used)).unwrap_or(0);
        if !self.looks.is_due(used) && !refused {
            return false;
        }
        let now = self.looks.look(used);
        self.refusals = refusals;
        let before = self.budget.level();
        let full = refused || self.gauge.read().is_some_and(Reading::is_nearly_full);
        let changed = self.budget.look(now, used, full);
        if changed {
            let level = self.budget.level();
            println!(
                "GPU memory: {} MB used, now seeing {:.1} km",
                used >> 20,
                self.seen_distance() / 1000.0
            );
            renderer.uploader().squeeze_textures(level.largest_texture);
        }
        if refused {
            self.source.loader.forget_broken();
            let tiles = self.scenery_tiles.iter();
            let broken = tiles.filter(|(_, objects)| !objects.iter().all(Object::is_whole));
            self.broken.extend(broken.map(|(&tile, _)| tile));
            if let Some(train) = &mut self.train {
                train.forget_broken();
            }
            renderer.rebuild_frame();
        }
        if refused || before != self.budget.level() {
            self.chosen_at = None;
        }
        // At the last level there is nothing more to give up.
        refused && changed
    }

    /// How far to see with the room there is, metres.
    pub(super) fn seen_distance(&self) -> f64 {
        /// The tiles this near are always there, so seeing less frees nothing.
        const LEAST: f64 = 1000.0;
        let distance = self.distance * self.budget.level().distance;
        distance.max(LEAST.min(self.distance))
    }
}

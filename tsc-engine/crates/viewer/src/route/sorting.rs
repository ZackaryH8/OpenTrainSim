//! Has the scenery that is there sorted for drawing, behind the scenes while driving.

use super::*;

impl RouteView {
    /// Shows the scenery tiles as they are now. With `wait` at once, and else when it is sorted,
    /// which takes some frames.
    pub(super) fn sort_scenery(&mut self, renderer: &mut Renderer, wait: bool) {
        if wait {
            if std::mem::take(&mut self.crowd_is_old) || self.backstage.is_busy() {
                self.backstage.cancel();
                let crowd = self.cast().crowd();
                self.show_crowd(renderer, crowd);
            }
            return;
        }
        if let Some((mut crowd, clock)) = self.backstage.take() {
            crowd.advance((self.clock - clock) as f32);
            self.show_crowd(renderer, crowd);
        }
        // One at a time, so that tiles that come together are sorted in together.
        if self.crowd_is_old && !self.backstage.is_busy() {
            self.crowd_is_old = false;
            let cast = self.cast();
            self.backstage.order(cast);
        }
    }

    /// Whether a tile is missing that can be seen from `here`. Tiles are asked for a whole tile
    /// before that.
    pub(super) fn is_late(&self, here: Tile) -> bool {
        let reach = self.seen_distance() / f64::from(TILE_SIZE);
        let steps = reach.ceil() as i32;
        (-steps..=steps)
            .flat_map(|x| (-steps..=steps).map(move |z| [here[0] + x, here[1] + z]))
            .filter(|&tile| is_within(tile, here, reach))
            .any(|tile| {
                !self.ground_tiles.contains_key(&tile) || !self.scenery_tiles.contains_key(&tile)
            })
    }

    /// Everything that has to be in the crowd.
    fn cast(&self) -> Cast {
        let train = self.train.as_ref();
        let signals = train.and_then(|train| train.signals.as_ref());
        Cast {
            tiles: self.scenery_tiles.values().cloned().collect(),
            clock: self.clock,
            scripted: signals.map_or_else(Arc::default, |signals| signals.objects().clone()),
            uploader: Some(self.source.loader.uploader().clone()),
        }
    }

    /// Puts a new crowd in place of the old one, with everything in it as it is at this moment.
    fn show_crowd(&mut self, renderer: &mut Renderer, crowd: Crowd) {
        let old = std::mem::replace(&mut self.crowd, crowd);
        self.backstage.drop(old);
        for lever in self.levers.values().flatten() {
            self.crowd.throw(lever.object, lever.ratio());
        }
        let signals = self.train.as_mut().and_then(|train| train.signals.as_mut());
        if let Some(signals) = signals {
            signals.dress_all(&mut self.crowd, &self.source.loader);
        }
        self.crowd
            .set_time(self.midnight_offset + self.clock, &self.source.loader);
        for (model, _) in &self.crowd.models {
            renderer.prepare(model);
        }
    }
}

/// Takes the tiles out that are not to be kept, and returns them.
pub(super) fn take_out<T>(
    tiles: &mut HashMap<Tile, T>,
    keep: impl Fn(Tile) -> bool,
) -> Vec<(Tile, T)> {
    tiles.extract_if(|&tile, _| !keep(tile)).collect()
}

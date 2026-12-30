//! Stands the plants of asset blocks on the ground.

use super::*;

impl Source {
    /// Adds what grows on the area `entity` outlines, if it outlines one.
    pub(super) fn plant(&self, entity: &world::Entity, objects: &mut Vec<Object>) {
        let (Some(planting), Some(place)) = (&entity.planting, &entity.placement) else {
            return;
        };
        let kinds = self.loader.planted_kinds(planting);
        for plant in planting.plants(place) {
            let Some(parts) = &kinds[plant.asset] else {
                continue;
            };
            let [x, z] = plant.position;
            let height = self.ground_at(x, z).unwrap_or(plant.height.into());
            let position = DVec3::new(x, height, z);
            objects.push(self.loader.planted(parts, position, plant.axes));
        }
    }

    /// The height of the ground between the points of the terrain around a place.
    pub(in crate::route) fn ground_at(&self, x: f64, z: f64) -> Option<f64> {
        let spacing = f64::from(Terrain::SPACING);
        let [west, south] = [x, z].map(|metres| (metres / spacing).floor() * spacing);
        let [east, north] = [x - west, z - south].map(|metres| (metres / spacing).clamp(0.0, 1.0));
        let at = |dx: f64, dz: f64| {
            self.height(DVec3::new(west + dx * spacing, 0.0, south + dz * spacing))
        };
        let here = at(0.0, 0.0)?;
        // Where a tile is missing next door, the ground goes on level.
        let [right, up, across] =
            [(1.0, 0.0), (0.0, 1.0), (1.0, 1.0)].map(|(dx, dz)| at(dx, dz).unwrap_or(here));
        let low = here + (right - here) * east;
        let high = up + (across - up) * east;
        Some(low + (high - low) * north)
    }
}

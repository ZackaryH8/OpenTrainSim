//! Stands the plants of asset blocks on the ground.

use super::*;
use render::Grove;

impl Source {
    /// What grows on the area `entity` outlines, if it outlines one: a grove for each of its kinds.
    pub(super) fn plant(&self, entity: &Entity) -> Vec<Grove> {
        let (Some(planting), Some(place)) = (&entity.planting, &entity.placement) else {
            return Vec::new();
        };
        let [first, second] = planting.assets.each_ref();
        let model = |id: &Option<BlueprintId>| self.loader.planted_model(id.as_ref()?);
        let Some(first) = model(first) else {
            return Vec::new();
        };
        let second = model(second);
        let ground = |x, z| self.ground_at(x, z).map(|height| height as f32);
        let plants = planting.plants(place, second.is_some(), ground);
        let bounds = plants.bounds.map(DVec3::from);
        let mut materials = 0;
        let mut groves = Vec::new();
        for (model, plants) in std::iter::once(first).chain(second).zip(&plants.kinds) {
            let placements = plants.iter().map(|plant| Placement {
                position: DVec3::new(plant.position[0], plant.height.into(), plant.position[1]),
                axes: Mat3::from_cols_array_2d(&plant.axes),
                palettes: [0; 2],
            });
            let placements: Vec<_> = placements.collect();
            let grove = Grove::new(
                self.loader.uploader(),
                &model,
                &placements,
                bounds,
                planting.thins,
                materials,
            );
            groves.extend(grove);
            materials += model.material_count();
        }
        groves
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

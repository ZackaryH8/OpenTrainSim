//! The tufts of grass, ferns and crops on the ground around the camera
//! (spec: `tsc-spec/specs/terrain.md`, "Flora").

use std::collections::HashMap;
use std::sync::Arc;

use glam::{DVec2, DVec3, Vec3};
use render::{Meadow, Renderer, Tuft};
use world::{GroundCells, GroundHole, Growth, PATCH, Seedling};

use super::*;
use crate::route::source::lock;

/// How far from the camera the middle of a patch is at most, in metres.
const REACH: f64 = 90.0;

/// The openings of the tunnels that are loaded.
#[derive(Default)]
pub(super) struct Openings {
    by_tile: HashMap<Tile, Vec<Opening>>,
    /// Goes up with every change.
    version: u64,
}

/// A rectangle on the ground, by its middle and its two half sides.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Opening {
    middle: DVec2,
    halves: [DVec2; 2],
}

impl Opening {
    /// The one a placed object makes, if it is a tunnel.
    fn of(entity: &Entity) -> Option<Self> {
        Some(GroundHole::new(&entity.placement?, entity.tunnel?).into())
    }

    /// Whether it reaches into a patch.
    fn touches(&self, patch: [i64; 2]) -> bool {
        let half = f64::from(PATCH) / 2.0;
        let away = self.middle - middle(patch);
        // Two rectangles are apart if they are along a side of one of them.
        let sides = [DVec2::X, DVec2::Y].into_iter().chain(self.halves);
        sides.into_iter().all(|side| {
            let side = side.normalize_or_zero();
            let own: f64 = self.halves.iter().map(|half| half.dot(side).abs()).sum();
            away.dot(side).abs() < own + half * (side.x.abs() + side.y.abs())
        })
    }
}

impl From<GroundHole> for Opening {
    fn from(hole: GroundHole) -> Self {
        let [corner, east, far, north] = hole.corners.map(DVec2::from);
        Self {
            middle: (corner + far) / 2.0,
            halves: [(east - corner) / 2.0, (north - corner) / 2.0],
        }
    }
}

/// The middle of a patch.
fn middle(patch: [i64; 2]) -> DVec2 {
    DVec2::from(patch.map(|at| (at as f64 + 0.5) * f64::from(PATCH)))
}

impl Source {
    /// Keeps the ground textures of a tile, for [`Tufts`].
    pub(super) fn keep_flora(&self, tile: Tile, cells: &GroundCells) {
        if self.style.flora_texture.is_some() {
            lock(&self.flora).insert(tile, Arc::new(cells.clone()));
        }
    }

    /// Keeps where the tunnels of a tile are, for [`Tufts`].
    pub(super) fn keep_openings<'a>(&self, tile: Tile, entities: impl Iterator<Item = &'a Entity>) {
        let openings: Vec<_> = entities.filter_map(Opening::of).collect();
        let mut known = lock(&self.openings);
        if known.by_tile.get(&tile).map_or(&[][..], |old| old) != openings {
            known.by_tile.insert(tile, openings);
            known.version += 1;
        }
    }

    pub(super) fn forget_flora(&self, keep: impl Fn(Tile) -> bool) {
        lock(&self.flora).retain(|&tile, _| keep(tile));
        // No version: what is that far off has no grass.
        lock(&self.openings).by_tile.retain(|&tile, _| keep(tile));
    }

    /// What grows in one patch. `None` while its ground is not loaded.
    fn patch(&self, patch: [i64; 2], templates: &[Vec<Seedling>; 5]) -> Option<Patch> {
        let per_tile = Terrain::SIZE as i64;
        let tile = patch.map(|at| at.div_euclid(per_tile) as i32);
        let cell = patch.map(|at| at.rem_euclid(per_tile) as usize);
        let cells = lock(&self.flora).get(&tile)?.clone();
        let bare = Patch::default();
        let Some(growth) = world::growth(&cells, &self.style, cell) else {
            return Some(bare);
        };
        let openings = lock(&self.openings);
        if openings
            .by_tile
            .values()
            .flatten()
            .any(|opening| opening.touches(patch))
        {
            return Some(bare);
        }
        drop(openings);
        let corner = patch.map(|at| at as f64 * f64::from(PATCH));
        let heights = templates[growth.template].iter().map(|seedling| {
            let [x, z] = [0, 1].map(|axis| corner[axis] + f64::from(seedling.at[axis]));
            self.ground_at(x, z)
        });
        Some(Patch {
            growth: Some(growth),
            heights: heights.collect::<Option<_>>()?,
        })
    }
}

/// What grows in a patch, with the height of the ground at each tuft of its template.
#[derive(Default)]
struct Patch {
    growth: Option<Growth>,
    heights: Vec<f64>,
}

impl Patch {
    /// The middle in height, with a metre for the plants.
    fn level(&self) -> f64 {
        let low = self.heights.iter().copied().fold(f64::INFINITY, f64::min);
        let high = self
            .heights
            .iter()
            .copied()
            .fold(f64::NEG_INFINITY, f64::max);
        (low + high + 1.0) / 2.0
    }
}

/// The tufts around the camera.
pub(super) struct Tufts {
    templates: [Vec<Seedling>; 5],
    patches: HashMap<[i64; 2], Patch>,
    /// Which [`Openings`] the patches were grown with.
    version: u64,
    /// The season the picture was loaded for.
    season: Option<i32>,
    meadow: Meadow,
    /// The way the wind has blown, ten times over.
    blown: f64,
}

impl Default for Tufts {
    fn default() -> Self {
        Self {
            templates: world::templates(),
            patches: HashMap::new(),
            version: 0,
            season: None,
            meadow: Meadow::default(),
            blown: 0.0,
        }
    }
}

impl Tufts {
    /// Lets the wind blow, in metres a second.
    pub(super) fn blow(&mut self, wind_speed: f32, seconds: f32) {
        self.blown += f64::from(wind_speed * seconds) * 10.0;
    }

    /// Grows what has come within reach of the camera and drops what has left it.
    pub(super) fn update(
        &mut self,
        source: &Source,
        renderer: &mut Renderer,
        camera: &Camera,
        season: i32,
    ) {
        const WINTER: i32 = 3;
        let Some(texture) = &source.style.flora_texture else {
            return;
        };
        if self.season != Some(season) {
            self.season = Some(season);
            let picture = (season != WINTER).then(|| source.loader.flora_picture(texture, season));
            renderer.set_flora_picture(picture.flatten());
        }
        self.meadow.tufts.clear();
        if season == WINTER {
            self.patches.clear();
            return;
        }
        let eye = camera.position;
        let version = lock(&source.openings).version;
        if self.version != version {
            self.version = version;
            self.patches.clear();
        }
        let near = |patch: [i64; 2]| middle(patch).distance(DVec2::new(eye.x, eye.z)) < REACH;
        self.patches.retain(|&patch, _| near(patch));
        let here = [eye.x, eye.z].map(|metres| (metres / f64::from(PATCH)).floor() as i64);
        let steps = (REACH / f64::from(PATCH)).ceil() as i64;
        let around = (-steps..=steps).flat_map(|x| (-steps..=steps).map(move |z| [x, z]));
        for patch in around.map(|[x, z]| [here[0] + x, here[1] + z]) {
            if near(patch)
                && !self.patches.contains_key(&patch)
                && let Some(grown) = source.patch(patch, &self.templates)
            {
                self.patches.insert(patch, grown);
            }
        }
        self.meadow.sways = sways(self.blown);
        self.gather(eye, camera.forward());
    }

    /// Puts the tufts that can be seen in order, the furthest first.
    fn gather(&mut self, eye: DVec3, ahead: Vec3) {
        /// More than half a patch and half a tuft across, metres.
        const SPARE: f32 = 10.0;
        let mut tufts: Vec<(f32, Tuft)> = Vec::new();
        for (&patch, grown) in &self.patches {
            let Some(growth) = grown.growth else { continue };
            let [x, z] = middle(patch).to_array();
            let away = DVec3::new(x, grown.level(), z) - eye;
            if away.length() >= REACH || away.as_vec3().dot(ahead) < -SPARE {
                continue;
            }
            let corner = patch.map(|at| at as f64 * f64::from(PATCH));
            let seedlings = self.templates[growth.template].iter().zip(&grown.heights);
            tufts.extend(seedlings.map(|(seedling, height)| {
                let [x, z] = [0, 1].map(|axis| corner[axis] + f64::from(seedling.at[axis]));
                let place = (DVec3::new(x, *height, z) - eye).as_vec3();
                let tuft = Tuft {
                    place: place.to_array(),
                    height: seedling.height,
                    half_width: seedling.half_width,
                    turn: seedling.turn,
                    brightness: seedling.brightness,
                    look: Tuft::look(growth.pictures[seedling.corner], seedling.sways),
                };
                (place.length_squared(), tuft)
            }));
        }
        tufts.sort_unstable_by(|a, b| b.0.total_cmp(&a.0));
        self.meadow
            .tufts
            .extend(tufts.into_iter().map(|(_, tuft)| tuft));
    }

    pub(super) fn meadow(&self) -> &Meadow {
        &self.meadow
    }
}

/// How far east and north the wind has moved the tops of each of three kinds.
fn sways(blown: f64) -> [[f32; 2]; 3] {
    [(0.08, 0.01, 0.12), (0.01, 0.02, 0.05), (0.07, 0.08, 0.08)].map(|(fast, slow, far)| {
        let ((sine, cosine), (slow_sine, slow_cosine)) =
            ((blown * fast).sin_cos(), (blown * slow).sin_cos());
        [sine * slow_sine * far, cosine * slow_cosine * far].map(|metres| metres as f32)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tunnel_keeps_the_patches_free_that_it_reaches_into() {
        // Turned by 45 degrees, 4 m wide and 40 m long.
        let side = 0.5_f64.sqrt();
        let opening = Opening {
            middle: DVec2::new(4.0, 4.0),
            halves: [DVec2::new(side, -side) * 2.0, DVec2::new(side, side) * 20.0],
        };
        assert!(opening.touches([0, 0]) && opening.touches([1, 1]) && opening.touches([-2, -2]));
        assert!(!opening.touches([2, 0]) && !opening.touches([3, 3]));
    }

    #[test]
    fn an_opening_is_where_the_ground_is_cut() {
        let corners = [[1.0, 2.0], [1.0, 6.0], [-9.0, 6.0], [-9.0, 2.0]];
        let opening = Opening {
            middle: DVec2::new(-4.0, 4.0),
            halves: [DVec2::new(0.0, 2.0), DVec2::new(-5.0, 0.0)],
        };
        assert_eq!(Opening::from(GroundHole { corners }), opening);
    }

    #[test]
    fn the_wind_moves_tops_a_little() {
        assert_eq!(sways(0.0), [[0.0, 0.12], [0.0, 0.05], [0.0, 0.08]]);
        let [east, north] = sways(1234.0)[0];
        assert!(east.hypot(north) <= 0.12);
    }
}

//! The tufts of grass, ferns and crops on the ground around the camera.

use std::collections::HashMap;
use std::sync::Arc;

use assets::{AlphaBlend, Draw, LodRange, Material, Model, Vertex, VertexBuffer};
use glam::{DVec3, Mat3};
use render::{Batch, GpuModel, Placement};
use world::{CurveShape, GroundCells, PATCH, Tuft};

use super::*;
use crate::route::source::lock;

/// How far from the camera tufts stand, in metres.
// ASSUMPTION(Q127): the original's reach, size of a tuft and clearance to track are not known.
const REACH: f32 = 150.0;
/// Each side of the square picture of a tuft, in metres.
const SIDE: f32 = 1.6;
/// How far from the middle of a curve nothing grows: track, then roads and lofts.
const CLEAR: [f32; 2] = [2.8, 2.0];

/// What the tufts need to know of a tile, worked out with its ground.
pub(super) struct Growth {
    cells: GroundCells,
    /// Points where nothing grows and how far around them, by patch, from the tile's
    /// south-west corner.
    clear: HashMap<[i32; 2], Vec<([f32; 2], f32)>>,
}

impl Source {
    /// Keeps what grows on a tile, for [`Tufts`].
    pub(super) fn keep_growth(&self, tile: Tile, cells: &GroundCells) {
        if self.style.flora_texture.is_none() {
            return;
        }
        let corner = tile.map(|at| f64::from(at) * f64::from(TILE_SIZE));
        let mut clear: HashMap<[i32; 2], Vec<([f32; 2], f32)>> = HashMap::new();
        let mut keep_clear = |curve: &world::Curve, radius: f32| {
            if matches!(curve.shape, CurveShape::Catenary { .. }) || !curve.length.is_finite() {
                return;
            }
            for metre in 0..=curve.length.clamp(0.0, TILE_SIZE) as u32 {
                let [x, z] = curve.at(metre as f32).position;
                let at = [(x - corner[0]) as f32, (z - corner[1]) as f32];
                let patch = at.map(|metres| (metres / PATCH).floor() as i32);
                clear.entry(patch).or_default().push((at, radius));
            }
        };
        let track = self.route.track_curves(tile);
        let track = track.inspect_err(|error| eprintln!("{error}"));
        for (_, curves) in track.unwrap_or_default() {
            curves.iter().for_each(|curve| keep_clear(curve, CLEAR[0]));
        }
        for network in [self.route.roads(tile), self.route.lofts(tile)] {
            let network = network.inspect_err(|error| eprintln!("{error}"));
            for ribbon in network.unwrap_or_default().ribbons {
                let curves = ribbon.curves.iter();
                curves.for_each(|curve| keep_clear(curve, CLEAR[1]));
            }
        }
        let growth = Growth {
            cells: cells.clone(),
            clear,
        };
        lock(&self.growth).insert(tile, Arc::new(growth));
    }

    /// The tufts of one patch, counted in [`PATCH`] squares from the route's origin, each at its
    /// height. `None` while its ground is not loaded.
    fn patch(&self, patch: [i64; 2]) -> Option<Vec<(u8, Placement)>> {
        let per_tile = (TILE_SIZE / PATCH) as i64;
        let tile = patch.map(|at| at.div_euclid(per_tile) as i32);
        let within = patch.map(|at| at.rem_euclid(per_tile) as usize);
        let (growth, around) = {
            let known = lock(&self.growth);
            let around: Vec<_> = (-1..=1)
                .flat_map(|x| (-1..=1).map(move |z| [x, z]))
                .filter_map(|[x, z]| {
                    let other = known.get(&[tile[0] + x, tile[1] + z])?;
                    Some(([x, z], other.clone()))
                })
                .collect();
            (known.get(&tile)?.clone(), around)
        };
        // The points that can be near this patch, from this tile's corner.
        let mut clear = Vec::new();
        for (offset, other) in &around {
            let shift = offset.map(|tiles| tiles as f32 * TILE_SIZE);
            let own = [0, 1].map(|axis| within[axis] as i32 - offset[axis] * per_tile as i32);
            for x in own[0] - 1..=own[0] + 1 {
                for z in own[1] - 1..=own[1] + 1 {
                    let points = other.clear.get(&[x, z]).into_iter().flatten();
                    clear.extend(points.map(|&([east, north], radius)| {
                        ([east + shift[0], north + shift[1]], radius)
                    }));
                }
            }
        }
        let seed = (u64::from(tile[0].cast_unsigned()) << 32) | u64::from(tile[1].cast_unsigned());
        let free = |tuft: &Tuft| {
            clear.iter().all(|&([east, north], radius)| {
                let [dx, dz] = [tuft.at[0] - east, tuft.at[1] - north];
                dx * dx + dz * dz > radius * radius
            })
        };
        let corner = tile.map(|at| f64::from(at) * f64::from(TILE_SIZE));
        let grown = world::tufts(&growth.cells, &self.style, within, seed);
        let placed = grown.into_iter().filter(free).filter_map(|tuft| {
            let x = corner[0] + f64::from(tuft.at[0]);
            let z = corner[1] + f64::from(tuft.at[1]);
            let position = DVec3::new(x, self.ground_at(x, z)?, z);
            let axes = Mat3::from_rotation_y(tuft.turn) * tuft.size;
            Some((tuft.picture, Placement { position, axes }))
        });
        Some(placed.collect())
    }
}

/// Two crossed cards with one of the sixteen pictures of the flora texture.
fn card(picture: u8, texture: &str) -> Model {
    // A little inside the picture's square, so that its neighbours do not show.
    let edge = 0.002;
    let [left, top] = [picture % 4, picture / 4].map(|at| f32::from(at) / 4.0 + edge);
    let [right, bottom] = [left, top].map(|at| at + 0.25 - 2.0 * edge);
    let half = SIDE / 2.0;
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    for across in [[half, 0.0], [0.0, half]] {
        let base = vertices.len() as u32;
        for (side, height, uv) in [
            (-1.0, 0.0, [left, bottom]),
            (1.0, 0.0, [right, bottom]),
            (1.0, SIDE, [right, top]),
            (-1.0, SIDE, [left, top]),
        ] {
            vertices.push(Vertex {
                position: [across[0] * side, height - 0.03, across[1] * side],
                normal: [0.0, 1.0, 0.0],
                uv: [uv; 4],
                tangent: [1.0, 0.0, 0.0],
                colour: [255; 4],
            });
        }
        indices.extend([0, 1, 2, 0, 2, 3].map(|corner| base + corner));
    }
    Model {
        materials: vec![Material {
            name: "Flora".to_owned(),
            shader: "TrainFlora.fx".to_owned(),
            textures: vec![texture.to_owned()],
            blend: AlphaBlend::None,
            alpha_test: Some(96),
            two_sided: true,
            depth_write: true,
            visible: true,
            specular_power: 0.0,
            custom: [0.0; 6],
            scroll: [0.0; 2],
            frames: None,
            animated: false,
        }],
        transforms: Vec::new(),
        draws: vec![Draw {
            material: 0,
            transform: None,
            bones: Vec::new(),
            vertex_buffer: 0,
            base_vertex: 0,
            first_index: 0,
            index_count: indices.len() as u32,
            lod: vec![LodRange {
                point: [0.0; 3],
                transform: None,
                further_than: None,
                nearer_than: REACH,
                coarsest: true,
            }],
            sort: None,
            collidable: false,
        }],
        vertex_buffers: vec![VertexBuffer {
            vertices,
            skin: Vec::new(),
        }],
        indices,
        min: [-half, -0.03, -half],
        max: [half, SIDE, half],
    }
}

/// The tufts around the camera.
#[derive(Default)]
pub(super) struct Tufts {
    patches: HashMap<[i64; 2], Vec<(u8, Placement)>>,
    /// Those of all patches, by picture.
    placed: [Vec<Placement>; 16],
    cards: [Option<Arc<GpuModel>>; 16],
    /// The season the cards were made for.
    season: Option<i32>,
}

impl Tufts {
    /// Grows what has come within reach of `eye` and drops what has left it.
    pub(super) fn update(&mut self, source: &Source, eye: DVec3, season: i32) {
        let Some(texture) = &source.style.flora_texture else {
            return;
        };
        if self.season != Some(season) {
            self.season = Some(season);
            self.cards = Default::default();
        }
        // ASSUMPTION(Q127): the pictures have the season's ending, and there are none in winter.
        let ending = match season {
            0 => "_Sp",
            2 => "_Au",
            3 => return self.clear(),
            _ => "",
        };
        let patch = f64::from(PATCH);
        let near = |at: [i64; 2]| {
            let [dx, dz] =
                [(at[0], eye.x), (at[1], eye.z)].map(|(at, eye)| (at as f64 + 0.5) * patch - eye);
            dx.hypot(dz) < f64::from(REACH) + patch / 2.0
        };
        let before = self.patches.len();
        self.patches.retain(|&at, _| near(at));
        let mut changed = self.patches.len() != before;
        let here = [eye.x, eye.z].map(|metres| (metres / patch).floor() as i64);
        let steps = (REACH / PATCH).ceil() as i64 + 1;
        for x in -steps..=steps {
            for z in -steps..=steps {
                let at = [here[0] + x, here[1] + z];
                if near(at)
                    && !self.patches.contains_key(&at)
                    && let Some(grown) = source.patch(at)
                {
                    self.patches.insert(at, grown);
                    changed = true;
                }
            }
        }
        if changed {
            self.placed.iter_mut().for_each(Vec::clear);
            for &(picture, placement) in self.patches.values().flatten() {
                self.placed[usize::from(picture)].push(placement);
            }
        }
        for (picture, placed) in (0..).zip(&self.placed) {
            let card_of = &mut self.cards[usize::from(picture)];
            if card_of.is_none() && !placed.is_empty() {
                *card_of = source
                    .loader
                    .flora_card(texture, ending, |name| card(picture, name));
            }
        }
    }

    fn clear(&mut self) {
        self.patches.clear();
        self.placed.iter_mut().for_each(Vec::clear);
    }

    pub(super) fn models(&self) -> impl Iterator<Item = &Arc<GpuModel>> {
        self.cards.iter().flatten()
    }

    pub(super) fn batches(&self) -> impl Iterator<Item = Batch<'_>> {
        let drawn = self.cards.iter().zip(&self.placed);
        drawn.filter_map(|(card, placements)| {
            Some(Batch {
                model: card.as_ref()?,
                placements,
                poses: &[],
            })
        })
    }
}

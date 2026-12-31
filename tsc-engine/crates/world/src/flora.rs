//! The grass, ferns and crops that grow on painted ground (`FloraIndex` of a terrain texture,
//! spec: `tsc-spec/specs/terrain.md`).

use crate::{CellLayer, GroundCells, GroundStyle, Terrain};

/// Metres along each side of the squares that tufts are worked out for.
pub const PATCH: f32 = 32.0;

/// What grows on a ground texture.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Flora {
    /// Which of the sixteen pictures of the flora texture, row by row from the top.
    pub picture: u8,
    /// `FloraDensity`.
    pub density: f32,
}

/// One tuft.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tuft {
    pub picture: u8,
    /// Metres east and north of the tile's south-west corner.
    pub at: [f32; 2],
    /// Radians.
    pub turn: f32,
    /// How large it is against the others.
    pub size: f32,
}

/// Places for a tuft along each side of a terrain cell.
const ACROSS: usize = 5;
/// The most tufts in one place.
const MOST: f32 = 3.0;

/// The tufts of a patch of a tile. `patch` counts [`PATCH`] squares east and north from the
/// tile's south-west corner; `seed` tells tiles apart. The same every time.
// ASSUMPTION(Q127): each texture grows as much as it shows at a place, one tuft
// stands in every 1.6 m square at a density of 1, and `FloraDensity` is at most 3 times that.
pub fn tufts(cells: &GroundCells, style: &GroundStyle, patch: [usize; 2], seed: u64) -> Vec<Tuft> {
    let per_side = (PATCH / Terrain::SPACING) as usize;
    let mut out = Vec::new();
    for north in patch[1] * per_side..(patch[1] + 1) * per_side {
        for east in patch[0] * per_side..(patch[0] + 1) * per_side {
            let index = north * Terrain::SIZE + east;
            let Some(range) = cells.cells.get(index) else {
                continue;
            };
            let layers = &cells.layers[range.start as usize..range.end as usize];
            let mut state = seed ^ (index as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15);
            let mut random = move || {
                state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
                let mut mixed = state;
                mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
                mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
                ((mixed ^ (mixed >> 31)) >> 40) as f32 / (1u32 << 24) as f32
            };
            for slot in 0..ACROSS * ACROSS {
                let u = ((slot % ACROSS) as f32 + random()) / ACROSS as f32;
                let v = ((slot / ACROSS) as f32 + random()) / ACROSS as f32;
                let Some(flora) = picked(layers, u, v, random())
                    .and_then(|number| style.textures.get(usize::from(number).checked_sub(1)?))
                    .and_then(|texture| texture.flora)
                else {
                    continue;
                };
                let wanted = flora.density.clamp(0.0, MOST);
                let mut left = wanted;
                while random() < left {
                    out.push(Tuft {
                        picture: flora.picture,
                        at: [
                            (east as f32 + u) * Terrain::SPACING,
                            (north as f32 + v) * Terrain::SPACING,
                        ],
                        turn: random() * std::f32::consts::TAU,
                        size: 0.7 + 0.6 * random(),
                    });
                    left -= 1.0;
                }
            }
        }
    }
    out
}

/// One of the textures showing at a place in a cell, `u` eastwards and `v` northwards from 0 to
/// 1: each as often as it shows, as `chance` goes from 0 to 1 (spec: `terrain.md`, "Blending
/// inside a cell", without the detail).
fn picked(layers: &[CellLayer], u: f32, v: f32, chance: f32) -> Option<u16> {
    let strength = |layer: &CellLayer| {
        let [south_west, south_east, north_west, north_east] = layer.strengths.map(f32::from);
        let south = south_west + (south_east - south_west) * u;
        let north = north_west + (north_east - north_west) * u;
        south + (north - south) * v
    };
    let mut so_far = f32::NEG_INFINITY;
    let mut picked = None;
    // Each in turn covers its share of what was there before, and what is left of the chance is
    // made even again for the next.
    let mut chance = chance;
    for layer in layers {
        let own = strength(layer);
        let share = if picked.is_none() {
            1.0
        } else {
            ((own - so_far) / 16.0).clamp(0.0, 1.0)
        };
        if chance < share {
            picked = Some(layer.texture);
            chance /= share;
        } else {
            chance = (chance - share) / (1.0 - share);
        }
        so_far = so_far.max(own);
    }
    picked
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::GroundTexture;

    /// Cells of which the first has grass in its west and bare rock in its east.
    fn ground(density: f32) -> (GroundCells, GroundStyle) {
        let texture = |flora| GroundTexture {
            name: String::new(),
            wang: false,
            seasons: Default::default(),
            flora,
        };
        let mut style = GroundStyle::default();
        style.textures = vec![
            texture(Some(Flora {
                picture: 3,
                density,
            })),
            texture(None),
        ];
        let cells = GroundCells {
            layers: vec![
                CellLayer {
                    texture: 1,
                    strengths: [0, -64, 0, -64],
                },
                CellLayer {
                    texture: 2,
                    strengths: [-64, 0, -64, 0],
                },
            ],
            cells: std::iter::once(0..2).collect(),
        };
        (cells, style)
    }

    #[test]
    fn tufts_grow_where_their_texture_shows() {
        let (cells, style) = ground(1.0);
        let grown = tufts(&cells, &style, [0, 0], 7);
        assert!(!grown.is_empty() && grown.len() < ACROSS * ACROSS);
        assert!(grown.iter().all(|t| t.picture == 3 && t.at[0] < 5.0));
        assert_eq!(grown, tufts(&cells, &style, [0, 0], 7));
        let (cells, style) = ground(0.0);
        assert!(tufts(&cells, &style, [0, 0], 7).is_empty());
    }
}

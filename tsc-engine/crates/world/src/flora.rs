//! The grass, ferns and crops that grow on painted ground (`cProceduralFlora`,
//! spec: `tsc-spec/specs/terrain.md`, "Flora").

use crate::random::Random;
use crate::{GroundCells, GroundStyle, Terrain};

/// Metres along each side of the squares that flora is worked out for: a cell of the terrain.
pub const PATCH: f32 = Terrain::SPACING;

/// What grows on a ground texture.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Flora {
    /// Which of the sixteen pictures of the flora texture, row by row from the top.
    pub picture: u8,
    /// `FloraDensity`.
    pub density: f32,
}

/// One tuft of a [`template`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Seedling {
    /// The corner of the patch that says what it is: south-west, north-west, north-east, south-east.
    pub corner: usize,
    /// Metres east and north of the patch's south-west corner.
    pub at: [f32; 2],
    pub height: f32,
    /// From its middle to its edge, metres.
    pub half_width: f32,
    /// Radians.
    pub turn: f32,
    pub brightness: f32,
    /// Which wind moves the top of the middle and of each edge: 0 none, or 1 to 3.
    pub sways: [u8; 5],
}

/// The highest mean density of each kind of patch. Above the last nothing grows.
const CLASSES: [f32; 5] = [0.2, 0.4, 0.6, 0.8, 1.0];
/// How likely something grows in a place for each unit of density.
const SHARE: f32 = 0.5;
/// How high what comes from a corner is against the others.
const CORNER_HEIGHTS: [f32; 4] = [0.8, 1.2, 0.8, 1.2];
/// Places along each side of a patch, one metre each.
const PLACES: usize = 8;

/// What grows in a patch: which of [`templates`] it is, and the picture for each corner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Growth {
    pub template: usize,
    pub pictures: [u8; 4],
}

/// The tufts of every patch, by how dense it is.
pub fn templates() -> [Vec<Seedling>; 5] {
    CLASSES.map(|density| template(density * SHARE))
}

/// Tufts in a patch where one grows in each place with this chance. The same every time.
fn template(chance: f32) -> Vec<Seedling> {
    let mut random = Random::new(0);
    let grows: [bool; PLACES * PLACES] = std::array::from_fn(|_| chance >= random.next());
    let places = (0..grows.len()).filter(|&place| grows[place]);
    places
        .map(|place| {
            let (x, z) = ((place % PLACES) as f32, (place / PLACES) as f32);
            let corner = corner_at([x, z].map(|at| at / PLACES as f32), random.next());
            // In this order, as each takes the next number.
            let at = [x + random.next(), z + random.next()];
            let height = (0.8 + 0.4 * random.next()) * CORNER_HEIGHTS[corner];
            let half_width = 0.8 + 0.4 * random.next();
            let turn = random.next() * std::f32::consts::FRAC_PI_2;
            let brightness = 1.0 - 0.3 * random.next();
            Seedling {
                corner,
                at,
                height,
                half_width,
                turn,
                brightness,
                sways: std::array::from_fn(|_| random.quarter()),
            }
        })
        .collect()
}

/// One of the four corners, the likelier the nearer it is. `x` and `z` go from 0 to 1.
fn corner_at([x, z]: [f32; 2], chance: f32) -> usize {
    let mut total = 0.0;
    let up_to = [[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]].map(|corner: [f32; 2]| {
        total += (1.0 - (x - corner[0]).hypot(z - corner[1])).max(0.0);
        total
    });
    let at = chance * total;
    up_to.iter().position(|&end| end > at).unwrap_or(3)
}

/// What grows in a cell of a tile, counted east and north from its south-west corner. Nothing does
/// unless something grows on the strongest texture of every corner.
pub fn growth(cells: &GroundCells, style: &GroundStyle, cell: [usize; 2]) -> Option<Growth> {
    let layers = cells.cells.get(cell[1] * Terrain::SIZE + cell[0])?;
    let layers = cells
        .layers
        .get(layers.start as usize..layers.end as usize)?;
    // The strengths are of the south-west, south-east, north-west and north-east.
    let mut flora = [None; 4];
    for (flora, corner) in flora.iter_mut().zip([0, 2, 3, 1]) {
        // The first where several are as strong.
        let strongest = layers
            .iter()
            .rev()
            .max_by_key(|layer| layer.strengths[corner])?;
        let texture = usize::from(strongest.texture).checked_sub(1)?;
        *flora = style.textures.get(texture)?.flora;
    }
    let [a, b, c, d] = flora;
    let flora = [a?, b?, c?, d?];
    let mean = flora.iter().map(|flora| flora.density).sum::<f32>() * 0.25;
    Some(Growth {
        template: CLASSES.iter().position(|&density| density >= mean)?,
        pictures: flora.map(|flora| flora.picture),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CellLayer, GroundTexture};

    /// One cell with grass, but for its east if `half`, where rock shows.
    fn ground(density: f32, half: bool) -> (GroundCells, GroundStyle) {
        let texture = |flora| GroundTexture {
            name: String::new(),
            seasons: Default::default(),
            wang: false,
            flora,
        };
        let mut style = GroundStyle::default();
        let grass = |picture| Some(Flora { picture, density });
        style.textures = vec![texture(grass(3)), texture(grass(5)), texture(None)];
        let east = if half { 3 } else { 2 };
        let cells = GroundCells {
            layers: vec![
                CellLayer {
                    texture: 1,
                    strengths: [0, -64, 0, -64],
                },
                CellLayer {
                    texture: east,
                    strengths: [0, 0, -64, 0],
                },
            ],
            cells: std::iter::once(0..2).collect(),
        };
        (cells, style)
    }

    #[test]
    fn a_patch_is_what_its_corners_are() {
        let grown = |density: f32, half: bool| {
            let (cells, style) = ground(density, half);
            growth(&cells, &style, [0, 0])
        };
        let expected = Growth {
            template: 1,
            pictures: [3, 3, 5, 5],
        };
        assert_eq!(grown(0.3, false), Some(expected));
        assert_eq!(grown(0.3, true), None);
        assert_eq!(grown(1.0, false).map(|growth| growth.template), Some(4));
        assert_eq!(grown(1.1, false), None);
    }

    #[test]
    fn denser_templates_have_more_tufts() {
        let templates = templates();
        let counts = templates.each_ref().map(Vec::len);
        assert!(counts.is_sorted() && counts[0] > 0 && counts[4] < 48);
        for seedling in templates.iter().flatten() {
            assert!(seedling.at.iter().all(|at| (0.0..=8.0).contains(at)));
            assert!((0.64..=1.44).contains(&seedling.height));
            assert!((0.8..=1.2).contains(&seedling.half_width));
        }
    }

    #[test]
    fn near_a_corner_it_is_the_one() {
        assert_eq!(corner_at([0.0, 0.0], 0.5), 0);
        assert_eq!(corner_at([0.0, 0.875], 0.5), 1);
        assert_eq!(corner_at([0.875, 0.875], 0.5), 2);
        assert_eq!(corner_at([0.875, 0.0], 0.6), 3);
        assert_eq!(corner_at([0.5, 0.5], 1.0), 3);
    }
}

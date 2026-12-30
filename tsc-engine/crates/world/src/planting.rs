//! Areas that are planted when loaded: forests, bushes and grass (`cIrregularAssetBlockComponent`,
//! spec: `tsc-spec/specs/formats/asset-blocks.md`).

use crate::view::View;
use crate::{BlueprintId, Placement};

/// The most plants one block makes, so that bad data cannot fill the memory.
const MOST: f64 = 200_000.0;

/// A polygon on the ground to be filled with copies of one or two blueprints.
#[derive(Debug, Clone, PartialEq)]
pub struct Planting {
    /// `AssetBP` and `AssetBP2`; `None` where none is named.
    pub assets: [Option<BlueprintId>; 2],
    seed: u32,
    /// Plants per square kilometre.
    density: f32,
    /// The share of the plants that are the first asset.
    ratio: f32,
    /// Each plant is this much larger or smaller at most, as a share of its size.
    scale_variance: f32,
    random_rotations: bool,
    /// The corners, from the object's origin.
    points: Vec<[f32; 3]>,
    /// Indices into `points`.
    triangles: Vec<[usize; 3]>,
}

/// One copy to stand in the world.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Plant {
    /// Which of [`Planting::assets`].
    pub asset: usize,
    /// East and north in metres.
    pub position: [f64; 2],
    /// The height of the polygon there, for where there is no terrain.
    pub height: f32,
    /// The directions of its X, Y and Z, as long as it is stretched.
    pub axes: [[f32; 3]; 3],
}

impl Planting {
    /// The one among the components of a placed object, if it has one.
    pub(crate) fn find(view: View) -> Option<Self> {
        let block = view
            .objects("Component")
            .find(|component| component.class() == "cIrregularAssetBlockComponent")?;
        let asset =
            |field| BlueprintId::find(block, field).filter(|id: &BlueprintId| !id.path.is_empty());
        let points = block.float_arrays::<4>("Point");
        let points: Vec<_> = points.into_iter().map(|[x, y, z, _]| [x, y, z]).collect();
        let indices = block.index_list("Triangulation");
        let triangles = indices
            .as_chunks::<3>()
            .0
            .iter()
            .filter(|corners| corners.iter().all(|&at| at < points.len()))
            .copied()
            .collect();
        Some(Self {
            assets: [asset("AssetBP"), asset("AssetBP2")],
            seed: block.find_i32("Seed").unwrap_or(0).cast_unsigned(),
            density: block.find_f32("Density").unwrap_or(0.0),
            ratio: block.find_f32("Ratio").unwrap_or(0.5),
            scale_variance: block.find_f32("ScaleVariance").unwrap_or(0.0),
            random_rotations: block.flag("RandomRotations"),
            points,
            triangles,
        })
    }

    /// The plants of a block whose object stands at `place`. The same every time.
    // ASSUMPTION(Q141): the density is per square kilometre, the plants are spread evenly at
    // random, and the size varies evenly by up to `ScaleVariance` either way. The original's
    // random numbers are not known, so single plants stand elsewhere than in the game.
    pub fn plants(&self, place: &Placement) -> Vec<Plant> {
        let [x_axis, y_axis, z_axis] = place.axes;
        let turned = |[x, y, z]: [f32; 3]| -> [f32; 3] {
            std::array::from_fn(|i| x * x_axis[i] + y * y_axis[i] + z * z_axis[i])
        };
        // The area up to and including each triangle, seen from above.
        let mut total = 0.0;
        let reach: Vec<f64> = self
            .triangles
            .iter()
            .map(|corners| {
                let [a, b, c] = corners.map(|at| self.points[at].map(f64::from));
                let area = (b[0] - a[0]) * (c[2] - a[2]) - (c[0] - a[0]) * (b[2] - a[2]);
                total += area.abs() / 2.0;
                total
            })
            .collect();
        let count = (total * f64::from(self.density) / 1e6).round();
        // Numbers that are none make nothing.
        if count.is_nan() || count < 1.0 {
            return Vec::new();
        }
        let mut random = Random(u64::from(self.seed));
        let origin = place.position.metres();
        (0..count.min(MOST) as usize)
            .map(|_| {
                let at = random.next() * total;
                let index = reach.partition_point(|&end| end <= at);
                let corners = self.triangles[index.min(reach.len() - 1)];
                let [a, b, c] = corners.map(|at| self.points[at]);
                let side = random.next().sqrt() as f32;
                let along = random.next() as f32;
                let weights = [1.0 - side, side * (1.0 - along), side * along];
                let local = std::array::from_fn(|i| {
                    weights[0] * a[i] + weights[1] * b[i] + weights[2] * c[i]
                });
                let offset = turned(local);
                let first = random.next() < f64::from(self.ratio);
                let asset = match (&self.assets, first) {
                    ([Some(_), Some(_)], true) | ([Some(_), None], _) => 0,
                    _ => 1,
                };
                let vary = (random.next() * 2.0 - 1.0) as f32;
                let size = (1.0 + vary * self.scale_variance.abs()).max(0.05);
                let turn = random.next() as f32 * std::f32::consts::TAU;
                let (sine, cosine) = if self.random_rotations {
                    turn.sin_cos()
                } else {
                    (0.0, 1.0)
                };
                let axes = [[cosine, 0.0, -sine], [0.0, 1.0, 0.0], [sine, 0.0, cosine]];
                Plant {
                    asset,
                    position: [
                        origin[0] + f64::from(offset[0]),
                        origin[1] + f64::from(offset[2]),
                    ],
                    height: place.height + offset[1],
                    axes: axes.map(|axis| axis.map(|part| part * size)),
                }
            })
            .collect()
    }
}

/// SplitMix64.
struct Random(u64);

impl Random {
    /// From 0 up to but not 1.
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((mixed ^ (mixed >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{entity, floats, records};
    use crate::tile::read_scenery;
    use crate::{Position, TILE_SIZE};

    /// An L of 100 m by 100 m with a 50 m square cut out of its north-east: 7500 m².
    fn block(density: f32) -> Planting {
        let points: String = [
            [0.0, 0.0],
            [100.0, 0.0],
            [100.0, 50.0],
            [50.0, 50.0],
            [50.0, 100.0],
            [0.0, 100.0],
        ]
        .iter()
        .map(|&[x, z]| floats("e", &[x, 1.0, z, 1.0]))
        .collect();
        let indices: String = [0, 1, 2, 0, 2, 3, 0, 3, 4, 0, 4, 5]
            .iter()
            .map(|at| format!(r#"<e d:type="sUInt32">{at}</e>"#))
            .collect();
        let component = format!(
            r#"<cIrregularAssetBlockComponent><Seed d:type="sInt32">7</Seed>
            <Density d:type="sFloat32">{density}</Density>
            <AssetBP><a><BlueprintSetID><s><Provider>P</Provider><Product>Q</Product></s>
            </BlueprintSetID><BlueprintID>Tree.xml</BlueprintID></a></AssetBP>
            <Ratio d:type="sFloat32">0.5</Ratio><ScaleVariance d:type="sFloat32">-0.4</ScaleVariance>
            <Point>{points}</Point><Triangulation>{indices}</Triangulation>
            </cIrregularAssetBlockComponent>"#
        );
        let entities = read_scenery(records(&entity(&component)).as_bytes()).unwrap();
        *entities[0].planting.clone().unwrap()
    }

    /// Turned a quarter, so that its own east is the world's north.
    fn place() -> Placement {
        Placement {
            position: Position {
                tile: [1, 0],
                offset: [10.0, 20.0],
            },
            height: 5.0,
            axes: [[0.0, 0.0, 1.0], [0.0, 1.0, 0.0], [-1.0, 0.0, 0.0]],
            scale: [1.0; 3],
        }
    }

    #[test]
    fn as_many_as_the_area_and_density_say_and_inside() {
        let plants = block(40_000.0).plants(&place());
        assert_eq!(plants.len(), 300);
        let west = f64::from(TILE_SIZE) + 10.0;
        for plant in &plants {
            let [east, north] = plant.position;
            let [x, z] = [north - 20.0, west - east];
            assert!((0.0..=100.0).contains(&x) && (0.0..=100.0).contains(&z));
            assert!(
                x <= 50.0 + 1e-3 || z <= 50.0 + 1e-3,
                "in the notch: {x} {z}"
            );
            assert!((plant.height - 6.0).abs() < 1e-3);
            // Only one asset is named, and it keeps its heading.
            assert_eq!(plant.asset, 0);
            assert!((0.6..=1.4).contains(&plant.axes[1][1]));
            assert_eq!(plant.axes[0][2], 0.0);
        }
        assert!(plants.iter().any(|plant| plant.position[1] > 80.0));
    }

    #[test]
    fn the_same_every_time_and_none_without_density() {
        let block_of = block(40_000.0);
        assert_eq!(block_of.plants(&place()), block_of.plants(&place()));
        assert!(block(0.0).plants(&place()).is_empty());
        assert!(block(f32::NAN).plants(&place()).is_empty());
    }
}

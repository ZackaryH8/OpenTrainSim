//! Areas that are planted when loaded: forests, bushes and grass (`cAssetBlockComponent` and
//! `cIrregularAssetBlockComponent`, spec: `tsc-spec/specs/formats/asset-blocks.md`).

use crate::random::Random;
use crate::view::View;
use crate::{BlueprintId, Placement};

/// A rectangle or polygon on the ground to be filled with copies of one or two blueprints.
#[derive(Debug, Clone, PartialEq)]
pub struct Planting {
    /// `AssetBP` and `AssetBP2`; `None` where none is named. Without the first nothing grows.
    pub assets: [Option<BlueprintId>; 2],
    /// `ThiningLods`: far away there are fewer plants instead of simpler ones.
    pub thins: bool,
    seed: u32,
    /// Plants per square kilometre.
    density: f32,
    /// The share of the plants that are the first asset.
    ratio: f32,
    /// How much higher a plant is at most, as a share of its height. In a rectangle, how far apart
    /// the highest and the lowest are.
    scale_variance: f32,
    random_rotations: bool,
    shape: Shape,
    /// Plants moved by hand: which one, and how far along the object's X and Z.
    moved: Vec<(i32, [f32; 2])>,
}

#[derive(Debug, Clone, PartialEq)]
enum Shape {
    Rectangle(Rectangle),
    Polygon(Polygon),
}

/// The area of a `cAssetBlockComponent`, with the object's origin in its middle.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Rectangle {
    /// Metres along the object's X and Z.
    size: [f32; 2],
    spread: Spread,
}

/// `Distribution`: how the plants of a rectangle are spread over it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Spread {
    /// One in each four cells of a grid.
    Even,
    Random,
    /// Within an ellipse, the denser the nearer to the middle.
    Angular,
}

/// The area of a `cIrregularAssetBlockComponent`.
#[derive(Debug, Clone, PartialEq)]
struct Polygon {
    /// The corners, from the object's origin.
    points: Vec<[f32; 3]>,
    /// Indices into `points`.
    triangles: Vec<[usize; 3]>,
    /// Square metres of all of it, and of each triangle.
    area: f32,
    triangle_areas: Vec<f32>,
}

/// Where a plant grows, from the object's origin along its own axes, before it is moved.
struct Spot {
    /// Metres along X and Z.
    at: [f32; 2],
    /// How many times as high as its model.
    height: f32,
    /// Radians about its own Y.
    turn: f32,
}

/// One copy to stand in the world.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Plant {
    /// East and north in metres, and the height.
    pub position: [f64; 2],
    pub height: f32,
    /// The directions of its X, Y and Z, as long as it is stretched.
    pub axes: [[f32; 3]; 3],
}

/// All plants of an area.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Plants {
    /// By which of [`Planting::assets`] they are.
    pub kinds: [Vec<Plant>; 2],
    /// The lowest and highest corner of the box the area is seen by: X, Y and Z. It lies around the
    /// plants as they would stand if the object were not turned.
    pub bounds: [[f64; 3]; 2],
}

impl Planting {
    /// The one among the components of a placed object, if it has one.
    pub(crate) fn find(view: View) -> Option<Self> {
        let (block, shape) = view.objects("Component").find_map(|component| {
            let shape = match component.class() {
                "cAssetBlockComponent" => Shape::Rectangle(Rectangle::read(component)?),
                "cIrregularAssetBlockComponent" => Shape::Polygon(Polygon::read(component)),
                _ => return None,
            };
            Some((component, shape))
        })?;
        let moved = block.objects("Offset").filter_map(|plant| {
            let by = plant.find_floats::<4>("Offset").map(|[x, z, ..]| [x, z]);
            let by = by.or_else(|| plant.find_floats::<2>("Offset"))?;
            Some((plant.find_i32("Index")?, by))
        });
        Some(Self {
            assets: ["AssetBP", "AssetBP2"].map(|field| BlueprintId::find(block, field)),
            thins: block.flag("ThiningLods"),
            seed: block.find_i32("Seed").unwrap_or(-1).cast_unsigned(),
            density: block.find_f32("Density").unwrap_or(10_000.0),
            ratio: block.find_f32("Ratio").unwrap_or(0.5),
            scale_variance: block.find_f32("ScaleVariance").unwrap_or(0.0),
            random_rotations: block.find_flag("RandomRotations").unwrap_or(true),
            moved: moved.collect(),
            shape,
        })
    }

    /// The plants of a block whose object stands at `place`, of two kinds if `mixed`. The same every
    /// time. `ground` gives the height of the ground east and north; where there is none, the
    /// object's own is taken.
    pub fn plants(
        &self,
        place: &Placement,
        mixed: bool,
        ground: impl Fn(f64, f64) -> Option<f32>,
    ) -> Plants {
        let mut random = Random::new(self.seed);
        let spots = self.spots(&mut random);
        if spots.is_empty() {
            return Plants::default();
        }
        let axes: [[f32; 3]; 3] =
            std::array::from_fn(|axis| place.axes[axis].map(|part| part * place.scale[axis]));
        let to_world = |[x, y, z]: [f32; 3]| -> [f32; 3] {
            std::array::from_fn(|i| x * axes[0][i] + y * axes[1][i] + z * axes[2][i])
        };
        let origin = place.position.metres();
        let mut moved = self.moved.iter().peekable();
        let mut lowest = [f32::INFINITY; 3];
        let mut highest = [f32::NEG_INFINITY; 3];
        let plants: Vec<_> = (0..)
            .zip(spots)
            .map(|(number, spot)| {
                let by = moved.next_if(|(index, _)| *index == number);
                let by = by.map_or([0.0; 2], |(_, by)| *by);
                let Spot { at, height, turn } = spot;
                let (x, z) = (at[0] + by[0], at[1] + by[1]);
                let level = to_world([x, 0.0, z]);
                let [east, north] = [0, 1].map(|at| origin[at] + f64::from(level[2 * at]));
                let y = ground(east, north).map_or(0.0, |ground| ground - place.height);
                for (axis, value) in [x, y, z].into_iter().enumerate() {
                    lowest[axis] = lowest[axis].min(value);
                    highest[axis] = highest[axis].max(value);
                }
                let offset = to_world([x, y, z]);
                let (sine, cosine) = if self.random_rotations {
                    turn.sin_cos()
                } else {
                    (0.0, 1.0)
                };
                Plant {
                    position: [0, 1].map(|at| origin[at] + f64::from(offset[2 * at])),
                    height: place.height + offset[1],
                    axes: [
                        to_world([cosine, 0.0, -sine]),
                        to_world([0.0, height, 0.0]),
                        to_world([sine, 0.0, cosine]),
                    ],
                }
            })
            .collect();
        let corner = |corner: [f32; 3]| {
            let own = [origin[0], place.height.into(), origin[1]];
            std::array::from_fn(|axis| own[axis] + f64::from(corner[axis]))
        };
        // Only after all of them stand is it settled which is which.
        let mut kinds = [Vec::new(), Vec::new()];
        for plant in plants {
            let second = mixed && random.next() > self.ratio;
            kinds[usize::from(second)].push(plant);
        }
        Plants {
            kinds,
            bounds: [corner(lowest), corner(highest)],
        }
    }

    /// Where the plants grow, in the order of their numbers.
    fn spots(&self, random: &mut Random) -> Vec<Spot> {
        let area = match &self.shape {
            Shape::Rectangle(Rectangle { size, .. }) => size[0] * size[1],
            Shape::Polygon(polygon) => polygon.area,
        };
        let count = (area * self.density / 1e6 + 0.5).floor();
        // Numbers that are none make nothing.
        if !count.is_finite() || count < 1.0 {
            return Vec::new();
        }
        match &self.shape {
            Shape::Rectangle(rectangle) => rectangle.spots(count, self.scale_variance, random),
            Shape::Polygon(polygon) => polygon.spots(count, self.scale_variance, random),
        }
    }
}

impl Rectangle {
    /// `None` if it has no size.
    // The game takes the blueprint's size then. No placed block seen leaves its own out.
    fn read(block: View) -> Option<Self> {
        Some(Self {
            size: [block.find_f32("Width")?, block.find_f32("Length")?],
            spread: match block.find_text("Distribution") {
                Some("Random") => Spread::Random,
                Some("AngularRandom") => Spread::Angular,
                _ => Spread::Even,
            },
        })
    }

    fn spots(&self, count: f32, scale_variance: f32, random: &mut Random) -> Vec<Spot> {
        let mut spots = Vec::new();
        let mut grow = |at, random: &mut Random| {
            let taller = (f32::from(random.byte()) - 128.0) * scale_variance / 255.0;
            spots.push(Spot {
                at,
                height: 1.0 + taller,
                // Drawn even if it is not used.
                turn: random.half_turn(),
            });
        };
        let [width, length] = self.size;
        match self.spread {
            Spread::Even => {
                let cell = (width * length / count).sqrt() / 2.0;
                let cells = self.size.map(|side| (side / cell + 0.5).floor() as i32);
                let steps = [0, 1].map(|axis| self.size[axis] / (cells[axis] + 1) as f32);
                for first in (0..cells[0].saturating_mul(cells[1])).step_by(4) {
                    let cell = first + i32::from(random.quarter());
                    let cell = [cell % cells[0], cell / cells[0]];
                    let at = [0, 1].map(|axis| {
                        let step = steps[axis];
                        let aside = step * 256.0 / (f32::from(random.byte()) - 512.0);
                        let start = self.size[axis] / 2.0 - step;
                        aside - start + cell[axis] as f32 * step
                    });
                    grow(at, random);
                }
            }
            Spread::Random => {
                for _ in 0..count as i32 {
                    let at = self.size.map(|side| random.next() * side - side / 2.0);
                    grow(at, random);
                }
            }
            Spread::Angular => {
                for _ in 0..count as i32 {
                    let out = random.next() - 0.5;
                    let (sine, cosine) = random.half_turn().sin_cos();
                    grow([cosine * out * width, sine * out * length], random);
                }
            }
        }
        spots
    }
}

impl Polygon {
    fn read(block: View) -> Self {
        let points = block.float_arrays::<4>("Point");
        let points: Vec<_> = points.into_iter().map(|[x, y, z, _]| [x, y, z]).collect();
        let indices = block.index_list("Triangulation");
        let triangles: Vec<_> = indices.as_chunks::<3>().0.to_vec();
        // Nothing can be made of a list with corners that are not there.
        let known = |corners: &[usize; 3]| corners.iter().all(|&at| at < points.len());
        let triangles = if triangles.iter().all(known) {
            triangles
        } else {
            Vec::new()
        };
        let mut triangle_areas = block.float_list("TriangleArea");
        let mut area = block.find_f32("Area");
        if triangle_areas.len() != triangles.len() {
            let sizes = triangles.iter().map(|corners| size(&points, *corners));
            triangle_areas = sizes.collect();
            area = None;
        }
        Self {
            area: area.unwrap_or_else(|| triangle_areas.iter().sum()),
            triangle_areas,
            points,
            triangles,
        }
    }

    fn spots(&self, count: f32, scale_variance: f32, random: &mut Random) -> Vec<Spot> {
        if self.points.len() < 3 || self.triangles.is_empty() {
            return Vec::new();
        }
        let spots = (0..count as i32).map(|_| {
            let [a, b, c] = self.triangle_at(random.next() * self.area);
            let side = random.next().sqrt();
            let along = random.next();
            let weights = [1.0 - side, (1.0 - along) * side, side * along];
            Spot {
                at: [0, 2]
                    .map(|axis| weights[0] * a[axis] + weights[1] * b[axis] + weights[2] * c[axis]),
                height: 1.0 + random.next() * scale_variance,
                // Drawn even if it is not used.
                turn: random.next() * std::f32::consts::TAU,
            }
        });
        spots.collect()
    }

    /// The corners of the triangle that has a share of the area, counted through all of them.
    fn triangle_at(&self, mut at: f32) -> [[f32; 3]; 3] {
        let last = self.triangles.len() - 1;
        let index = self.triangle_areas[..last].iter().position(|&area| {
            let here = at <= area;
            if !here {
                at -= area;
            }
            here
        });
        self.triangles[index.unwrap_or(last)].map(|corner| self.points[corner])
    }
}

/// The size of a triangle, however it is tilted.
fn size(points: &[[f32; 3]], corners: [usize; 3]) -> f32 {
    let [a, b, c] = corners.map(|at| points[at]);
    let between = |to: [f32; 3]| -> [f32; 3] { std::array::from_fn(|i| to[i] - a[i]) };
    let (u, v) = (between(b), between(c));
    let cross = [
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ];
    cross.iter().map(|part| part * part).sum::<f32>().sqrt() / 2.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{entity, floats, records};
    use crate::tile::read_scenery;
    use crate::{Position, TILE_SIZE};

    /// An L of 100 m by 100 m with a 50 m square cut out of its north-east: 7500 m².
    fn block(density: f32, more: &str) -> Planting {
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
            <ScaleVariance d:type="sFloat32">-0.4</ScaleVariance>
            <Point>{points}</Point><Triangulation>{indices}</Triangulation>{more}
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

    /// Where a plant is from the object's origin, along the object's own axes.
    fn own(plant: &Plant) -> [f64; 2] {
        let [east, north] = plant.position;
        [north - 20.0, f64::from(TILE_SIZE) + 10.0 - east]
    }

    #[test]
    fn as_many_as_the_area_and_density_say_and_inside() {
        let plants = block(40_000.0, "").plants(&place(), false, |_, _| Some(8.0));
        let [first, second] = &plants.kinds;
        assert_eq!((first.len(), second.len()), (300, 0));
        for plant in first {
            let [x, z] = own(plant);
            assert!((0.0..=100.0).contains(&x) && (0.0..=100.0).contains(&z));
            assert!(x <= 50.001 || z <= 50.001, "in the notch: {x} {z}");
            assert!((plant.height - 8.0).abs() < 1e-3);
            // Only the height varies, and only downwards.
            assert!((0.6..=1.0).contains(&plant.axes[1][1]));
            let [x, _, z] = plant.axes[0];
            assert!((x.hypot(z) - 1.0).abs() < 1e-6);
        }
        assert!(first.iter().any(|plant| own(plant)[0] > 80.0));
        // The box is as wide as the area is before it is turned.
        let [low, high] = plants.bounds;
        assert!(low[0] >= 1034.0 && high[0] <= 1134.001 && high[0] > 1114.0);
        assert_eq!((low[1], high[1]), (8.0, 8.0));
    }

    /// A rectangle of 60 m by 20 m with 30 plants.
    fn rectangle(more: &str) -> Planting {
        let component = format!(
            r#"<cAssetBlockComponent><Width d:type="sFloat32">60</Width>
            <Length d:type="sFloat32">20</Length><Seed d:type="sInt32">7</Seed>
            <Density d:type="sFloat32">25000</Density>
            <ScaleVariance d:type="sFloat32">0.5</ScaleVariance>{more}
            </cAssetBlockComponent>"#
        );
        let entities = read_scenery(records(&entity(&component)).as_bytes()).unwrap();
        *entities[0].planting.clone().unwrap()
    }

    /// Where the plants of such a rectangle are, from its middle, and how high.
    fn spread(distribution: &str) -> Vec<([f64; 2], f32)> {
        let more = format!(r#"<Distribution d:type="cDeltaString">{distribution}</Distribution>"#);
        let plants = rectangle(&more).plants(&place(), false, |_, _| None);
        let first = plants.kinds[0].iter();
        first.map(|plant| (own(plant), plant.axes[1][1])).collect()
    }

    #[test]
    fn a_rectangle_lies_around_its_object() {
        // The even one is as many as a quarter of its cells, here 19 by 6.
        for (distribution, count) in [("Random", 30), ("UniformRandom", 29), ("AngularRandom", 30)]
        {
            let plants = spread(distribution);
            assert_eq!(plants.len(), count, "{distribution}");
            for &([x, z], height) in &plants {
                assert!(x.abs() <= 30.001 && z.abs() <= 10.001, "{x} {z}");
                assert!((0.74..=1.26).contains(&height));
            }
            for axis in [0, 1] {
                let sides = plants.iter().map(|(at, _)| at[axis] > 0.0);
                assert!((5..=25).contains(&sides.filter(|&side| side).count()));
            }
        }
        // Without the field they are even.
        let plain = rectangle("").plants(&place(), false, |_, _| None);
        let plain: Vec<_> = plain.kinds[0].iter().map(own).collect();
        let even: Vec<_> = spread("UniformRandom").iter().map(|(at, _)| *at).collect();
        assert_eq!(plain, even);
    }

    #[test]
    fn angular_plants_stand_in_an_ellipse() {
        for ([x, z], _) in spread("AngularRandom") {
            assert!((x / 30.0).hypot(z / 10.0) <= 1.0001);
        }
    }

    #[test]
    fn a_rectangle_takes_its_numbers_in_the_order_of_the_original() {
        let close = |a: f64, b: f32| (a - f64::from(b)).abs() < 1e-3;
        let mut random = Random::new(7);
        let x = random.next() * 60.0 - 30.0;
        let z = random.next() * 20.0 - 10.0;
        let height = 1.0 + (f32::from(random.byte()) - 128.0) / 510.0;
        let _turn = random.half_turn();
        let second = random.next() * 60.0 - 30.0;
        let plants = spread("Random");
        assert!(close(plants[0].0[0], x) && close(plants[0].0[1], z));
        assert!((plants[0].1 - height).abs() < 1e-6);
        assert!(close(plants[1].0[0], second));

        let mut random = Random::new(7);
        let column = f32::from(random.quarter());
        let step = 60.0 / 20.0;
        let x = column * step - 27.0 - step * 256.0 / (512.0 - f32::from(random.byte()));
        assert!(close(spread("UniformRandom")[0].0[0], x));
    }

    #[test]
    fn the_numbers_come_in_the_order_of_the_original() {
        let block = block(
            40_000.0,
            r#"<RandomRotations d:type="bool">0</RandomRotations>"#,
        );
        let plants = block.plants(&place(), true, |_, _| None);
        let mut random = Random::new(7);
        let at = random.next() * 7500.0;
        let (side, along, taller) = (random.next().sqrt(), random.next(), random.next());
        // The first number is small, so it is in the first triangle.
        assert!(at < 2500.0);
        let x = side * (1.0 - along) * 100.0 + side * along * 100.0;
        let z = side * along * 50.0;
        // The kinds come after five numbers for each plant.
        let mut later = Random::new(7);
        (0..1500).for_each(|_| _ = later.next());
        let kind = usize::from(later.next() > 0.5);
        let first = &plants.kinds[kind][0];
        let [own_x, own_z] = own(first);
        assert!((own_x - f64::from(x)).abs() < 1e-3 && (own_z - f64::from(z)).abs() < 1e-3);
        assert!((first.axes[1][1] - (1.0 - 0.4 * taller)).abs() < 1e-6);
        assert_eq!(first.axes[0], [0.0, 0.0, 1.0]);
        let [first, second] = &plants.kinds;
        assert_eq!(first.len() + second.len(), 300);
        assert!((100..200).contains(&second.len()));
    }

    #[test]
    fn plants_that_were_moved_stand_elsewhere() {
        let offset = floats("Offset", &[3.0, -2.0, 0.0, 0.0]);
        let list = format!(
            r#"<Offset><cOffsetElement><Index d:type="sInt32">1</Index>{offset}</cOffsetElement></Offset>"#
        );
        let [before, after] = [String::new(), list].map(|more| {
            let plants = block(40_000.0, &more).plants(&place(), false, |_, _| None);
            plants.kinds[0].iter().map(own).collect::<Vec<_>>()
        });
        assert_eq!(before[0], after[0]);
        assert!((after[1][0] - before[1][0] - 3.0).abs() < 1e-3);
        assert!((after[1][1] - before[1][1] + 2.0).abs() < 1e-3);
        assert_eq!(before[2..], after[2..]);
    }

    #[test]
    fn the_same_every_time_and_none_without_density() {
        let grown = |density: f32| block(density, "").plants(&place(), false, |_, _| None);
        assert_eq!(grown(40_000.0), grown(40_000.0));
        assert_eq!(grown(0.0), Plants::default());
        assert_eq!(grown(f32::NAN), Plants::default());
    }
}

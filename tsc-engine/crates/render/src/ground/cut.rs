//! Cutting holes into the ground of a tile. Spec: `tsc-spec/specs/terrain.md`, "Holes".

use glam::{Vec2, Vec3};

use super::{AT, CELLS, Ground, GroundPoint, Vertex, indices, vertices};

/// The south-west and north-east corner of all holes of a tile, in metres from its own.
pub(super) type HoleBounds = [[f32; 2]; 2];

/// The ground of a tile with holes in it, which is too different from the other tiles' to share
/// their triangles.
pub struct GroundCut {
    pub(super) vertices: Vec<Vertex>,
    /// The triangles of every level of detail.
    pub(super) levels: Vec<Vec<u32>>,
    pub(super) bounds: HoleBounds,
}

/// A corner of a piece of ground.
#[derive(Debug, Clone, Copy)]
struct Corner {
    /// In samples from the tile's south-west corner.
    at: Vec2,
    height: f32,
    normal: Vec2,
}

/// The four corners of a hole, anticlockwise seen from above with north up.
type Hole = [Vec2; 4];

/// Closer than this to a hole's edge, in samples, is on it.
const ON_EDGE: f32 = 1e-4;

impl GroundCut {
    /// Cuts `holes`, given by their corners in order, in metres east and north of the tile's
    /// south-west corner. `None` if none of them is on the tile.
    pub fn new(points: &[GroundPoint], holes: &[[[f32; 2]; 4]]) -> Option<Self> {
        let holes: Vec<Hole> = holes
            .iter()
            .map(|corners| anticlockwise(corners.map(|at| Vec2::from(at) / super::SPACING)))
            .filter(|hole| {
                let (low, high) = bounds(hole);
                low.max_element() < CELLS as f32 && high.min_element() > 0.0
            })
            .collect();
        if holes.is_empty() {
            return None;
        }
        let mut vertices = vertices(points);
        let levels = (0..Ground::LEVELS)
            .map(|level| cut(&mut vertices, &indices(1 << level), &holes))
            .collect();
        let (low, high) = holes
            .iter()
            .map(bounds)
            .reduce(|(low, high), (from, to)| (low.min(from), high.max(to)))?;
        Some(Self {
            vertices,
            levels,
            bounds: [low, high].map(|at| (at * super::SPACING).to_array()),
        })
    }
}

/// The triangles that are left, with the corners they need added to `vertices`.
fn cut(vertices: &mut Vec<Vertex>, triangles: &[u32], holes: &[Hole]) -> Vec<u32> {
    let limits: Vec<_> = holes.iter().map(bounds).collect();
    let mut left = Vec::with_capacity(triangles.len());
    for triangle in triangles.as_chunks::<3>().0 {
        let whole = triangle.map(|index| Corner::of(&vertices[index as usize]));
        let (low, high) = bounds(&whole.map(|corner| corner.at));
        let mut pieces = vec![whole.to_vec()];
        let mut is_whole = true;
        for (hole, &(from, to)) in holes.iter().zip(&limits) {
            if low.cmpgt(to).any() || high.cmplt(from).any() {
                continue;
            }
            let mut rest = Vec::new();
            for piece in pieces {
                match outside(&piece, hole) {
                    None => rest.push(piece),
                    Some(cut) => {
                        is_whole = false;
                        rest.extend(cut);
                    }
                }
            }
            pieces = rest;
        }
        if is_whole {
            left.extend(triangle);
            continue;
        }
        for piece in pieces {
            let first = vertices.len() as u32;
            vertices.extend(piece.iter().map(Corner::vertex));
            for next in 1..piece.len() as u32 - 1 {
                left.extend([first, first + next, first + next + 1]);
            }
        }
    }
    if left.is_empty() {
        // All of it is gone, but a buffer cannot be empty.
        left = vec![0; 3];
    }
    left
}

/// What a hole leaves of a piece of ground, in pieces without inward corners. `None` if it is
/// not touched.
fn outside(piece: &[Corner], hole: &Hole) -> Option<Vec<Vec<Corner>>> {
    let mut inside = piece.to_vec();
    let mut left = Vec::new();
    for (index, &from) in hole.iter().enumerate() {
        let (within, beyond) = split(&inside, from, hole[(index + 1) % 4]);
        if is_seen(&beyond) {
            left.push(beyond);
        }
        if !is_seen(&within) {
            return None;
        }
        inside = within;
    }
    Some(left)
}

/// The parts of a piece to the left and to the right of a line, in the same order around.
fn split(piece: &[Corner], from: Vec2, to: Vec2) -> (Vec<Corner>, Vec<Corner>) {
    let Some(along) = (to - from).try_normalize() else {
        return (Vec::new(), piece.to_vec());
    };
    let distance = |corner: &Corner| along.perp_dot(corner.at - from);
    if !piece.iter().any(|corner| distance(corner) > ON_EDGE) {
        return (Vec::new(), piece.to_vec());
    }
    let (mut left, mut right) = (Vec::new(), Vec::new());
    for (index, corner) in piece.iter().enumerate() {
        let next = &piece[(index + 1) % piece.len()];
        let (here, there) = (distance(corner), distance(next));
        if here >= -ON_EDGE {
            left.push(*corner);
        }
        if here <= ON_EDGE {
            right.push(*corner);
        }
        if here.min(there) < -ON_EDGE && here.max(there) > ON_EDGE {
            let middle = corner.towards(next, here / (here - there));
            left.push(middle);
            right.push(middle);
        }
    }
    (left, right)
}

/// Whether a piece is more than a line. Skirts are upright, so its size from above does not tell.
fn is_seen(piece: &[Corner]) -> bool {
    let place = |corner: &Corner| Vec3::new(corner.at.x, corner.height, corner.at.y);
    let Some(first) = piece.first().map(place) else {
        return false;
    };
    let area: Vec3 = piece
        .windows(2)
        .map(|pair| (place(&pair[0]) - first).cross(place(&pair[1]) - first))
        .sum();
    area.length() > ON_EDGE
}

fn bounds<const N: usize>(corners: &[Vec2; N]) -> (Vec2, Vec2) {
    corners
        .iter()
        .fold((Vec2::MAX, Vec2::MIN), |(low, high), &at| {
            (low.min(at), high.max(at))
        })
}

fn anticlockwise(mut hole: Hole) -> Hole {
    if (hole[1] - hole[0]).perp_dot(hole[2] - hole[0]) < 0.0 {
        hole.reverse();
    }
    hole
}

impl Corner {
    fn of(vertex: &Vertex) -> Self {
        Self {
            at: Vec2::from(vertex.at.map(|at| f32::from(at) / AT)),
            height: vertex.height,
            normal: Vec2::from(vertex.normal.map(f32::from)),
        }
    }

    fn vertex(&self) -> Vertex {
        Vertex {
            height: self.height,
            at: (self.at * AT).round().to_array().map(|at| at as u16),
            normal: self.normal.round().to_array().map(|part| part as i16),
        }
    }

    fn towards(&self, other: &Self, part: f32) -> Self {
        Self {
            at: self.at.lerp(other.at, part),
            height: self.height + (other.height - self.height) * part,
            normal: self.normal.lerp(other.normal, part),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::SIDE;
    use super::*;

    /// A slope, so that heights tell where a corner is.
    fn points() -> Vec<GroundPoint> {
        let point = |index: usize| GroundPoint {
            height: (index % SIDE) as f32 + 2.0 * (index / SIDE) as f32,
            slope: [0.0; 2],
        };
        (0..SIDE * SIDE).map(point).collect()
    }

    /// A rectangle by its middle, its sides and how far it is turned.
    fn hole(middle: [f32; 2], sides: [f32; 2], turn: f32) -> [[f32; 2]; 4] {
        [[-0.5, -0.5], [0.5, -0.5], [0.5, 0.5], [-0.5, 0.5]].map(|corner| {
            let corner = Vec2::from_angle(turn).rotate(Vec2::from(corner) * Vec2::from(sides));
            (Vec2::from(middle) + corner).to_array()
        })
    }

    /// Square metres of ground from above, and metres of skirt, for every level.
    fn measure(cut: &GroundCut) -> Vec<(f32, f32)> {
        let measure = |triangles: &Vec<u32>| {
            let (mut ground, mut skirt) = (0.0, 0.0);
            for corners in triangles.chunks(3) {
                let [a, b, c] = [0, 1, 2].map(|i| {
                    let corner = Corner::of(&cut.vertices[corners[i] as usize]);
                    corner.at.extend(corner.height) * Vec3::new(8.0, 8.0, 1.0)
                });
                let normal = (b - a).cross(c - a) / 2.0;
                // Anticlockwise from above, as before the cut.
                assert!(normal.z > -0.5, "{a} {b} {c}");
                ground += normal.z;
                if normal.z.abs() < 1e-3 {
                    skirt += normal.length() / 20.0;
                }
            }
            (ground, skirt)
        };
        cut.levels.iter().map(measure).collect()
    }

    fn check(holes: &[[[f32; 2]; 4]], ground: f32, skirt: f32) {
        let cut = GroundCut::new(&points(), holes).unwrap();
        assert_eq!(cut.levels.len(), Ground::LEVELS as usize);
        for (level, (area, length)) in measure(&cut).into_iter().enumerate() {
            let missing = 1024.0 * 1024.0 - area;
            assert!((missing - ground).abs() < 2.0, "{level}: {missing}");
            let missing = 4096.0 - length;
            assert!((missing - skirt).abs() < 0.5, "{level}: {missing}");
        }
    }

    #[test]
    fn as_much_ground_is_missing_as_the_holes_are_large() {
        // Smaller than a triangle, across many, and turned the other way round.
        check(&[hole([101.0, 203.0], [2.0, 1.0], 0.3)], 2.0, 0.0);
        check(&[hole([500.0, 300.0], [88.0, 31.0], 0.4)], 2728.0, 0.0);
        let mut turned = hole([500.0, 300.0], [88.0, 31.0], 0.4);
        turned.reverse();
        check(&[turned], 2728.0, 0.0);
        // Along the cells, on their edges.
        check(&[hole([80.0, 80.0], [32.0, 16.0], 0.0)], 512.0, 0.0);
    }

    #[test]
    fn holes_can_overlap() {
        let holes = [
            hole([500.0, 500.0], [40.0, 10.0], 0.0),
            hole([500.0, 500.0], [10.0, 40.0], 0.0),
        ];
        check(&holes, 700.0, 0.0);
    }

    #[test]
    fn a_hole_across_the_edge_takes_the_skirt_with_it() {
        check(&[hole([1024.0, 300.0], [40.0, 30.0], 0.0)], 600.0, 30.0);
        check(&[hole([0.0, 0.0], [40.0, 20.0], 0.0)], 200.0, 30.0);
    }

    #[test]
    fn new_corners_are_on_the_ground_that_was_there() {
        let cut = GroundCut::new(&points(), &[hole([500.0, 300.0], [88.0, 31.0], 0.4)]).unwrap();
        let added = &cut.vertices[vertices(&points()).len()..];
        assert!(!added.is_empty());
        for corner in added.iter().map(Corner::of) {
            assert!((corner.height - corner.at.x - 2.0 * corner.at.y).abs() < 0.02);
        }
    }

    #[test]
    fn only_holes_near_the_camera_are_cut() {
        let hole = hole([500.0, 300.0], [40.0, 20.0], 0.0);
        let bounds = GroundCut::new(&points(), &[hole]).unwrap().bounds;
        assert_eq!(bounds, [[480.0, 290.0], [520.0, 310.0]]);
        let near = |east, north| super::super::is_near(&bounds, [east, north]);
        assert!(near(500.0, 300.0) && near(-1430.0, 2220.0));
        assert!(!near(-1450.0, 300.0) && !near(500.0, 2240.0));
    }

    #[test]
    fn what_is_drawn_without_holes_comes_first() {
        let plain = vertices(&points());
        let hole = hole([500.0, 300.0], [88.0, 31.0], 0.4);
        let cut = GroundCut::new(&points(), &[hole]).unwrap();
        let bytes = bytemuck::cast_slice::<_, u8>(&plain);
        assert!(bytemuck::cast_slice::<_, u8>(&cut.vertices).starts_with(bytes));
    }

    #[test]
    fn a_tile_without_holes_is_left_alone() {
        assert!(GroundCut::new(&points(), &[]).is_none());
        let beyond = hole([1100.0, 300.0], [40.0, 30.0], 0.0);
        assert!(GroundCut::new(&points(), &[beyond]).is_none());
        let all = hole([512.0, 512.0], [3000.0, 3000.0], 0.0);
        let cut = GroundCut::new(&points(), &[all]).unwrap();
        assert!(cut.levels.iter().all(|level| *level == [0; 3]));
    }
}

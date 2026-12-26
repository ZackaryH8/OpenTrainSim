//! Which node of a model a ray hits first, for pointing at things with the mouse.

use assets::Model;
use glam::{Mat4, Vec3};

/// The triangles of a model, kept on the CPU.
pub struct PickMesh {
    /// The node names, by node.
    names: Vec<String>,
    parts: Vec<Part>,
}

struct Part {
    node: Option<usize>,
    triangles: Vec<[Vec3; 3]>,
}

impl PickMesh {
    /// What the original tests: every surface of the coarsest level of detail, and those
    /// outside any level, whatever the distance. That includes surfaces that are never drawn,
    /// such as the `Invisible` boxes cabs have around small buttons.
    pub fn new(model: &Model) -> Self {
        let parts = model
            .draws
            .iter()
            .filter(|draw| draw.lod.iter().all(|range| range.coarsest))
            .map(|draw| {
                let vertices = &model.vertex_buffers[draw.vertex_buffer].vertices;
                let range = draw.first_index as usize..;
                let triangles = model.indices[range][..draw.index_count as usize]
                    .as_chunks::<3>()
                    .0
                    .iter()
                    .map(|corners| {
                        corners.map(|index| {
                            Vec3::from(vertices[(draw.base_vertex + index) as usize].position)
                        })
                    })
                    .collect();
                Part {
                    node: draw.transform,
                    triangles,
                }
            })
            .collect();
        Self {
            names: model.transforms.iter().map(|t| t.name.clone()).collect(),
            parts,
        }
    }

    /// Whether any surface lies within `length` of `origin` along `direction`, both in the
    /// model's space; distances are in lengths of `direction`.
    pub fn blocks(
        &self,
        origin: Vec3,
        direction: Vec3,
        length: f32,
        place: impl Fn(Option<usize>) -> Mat4,
    ) -> bool {
        self.parts.iter().any(|part| {
            let back = place(part.node).inverse();
            let (origin, direction) = (
                back.transform_point3(origin),
                back.transform_vector3(direction),
            );
            part.triangles.iter().any(|&triangle| {
                hit(origin, direction, triangle).is_some_and(|distance| distance < length)
            })
        })
    }

    /// The name of the node of the nearest surface within `length` of `origin` along
    /// `direction` (of length 1), in the model's space, met from either side. `place` gives
    /// the matrix from a node to the model; a node that is hidden is still hit, as in the
    /// original. `None` if nothing is hit or what is hit belongs to no node.
    pub fn pick(
        &self,
        origin: Vec3,
        direction: Vec3,
        length: f32,
        place: impl Fn(Option<usize>) -> Mat4,
    ) -> Option<&str> {
        self.nearest(origin, direction, length, |node| Some(place(node)))?
            .1
    }

    /// As [`pick`](Self::pick), with how far off the surface is, and passing through the nodes
    /// `place` gives no matrix for.
    pub fn nearest(
        &self,
        origin: Vec3,
        direction: Vec3,
        length: f32,
        place: impl Fn(Option<usize>) -> Option<Mat4>,
    ) -> Option<(f32, Option<&str>)> {
        let mut nearest = None;
        let mut reach = length;
        for part in &self.parts {
            let Some(to_model) = place(part.node) else {
                continue;
            };
            // Into the node's space, where distances along the ray stay the same numbers.
            let back = to_model.inverse();
            let (origin, direction) = (
                back.transform_point3(origin),
                back.transform_vector3(direction),
            );
            for &triangle in &part.triangles {
                if let Some(distance) = hit(origin, direction, triangle)
                    && distance < reach
                {
                    reach = distance;
                    nearest = Some(part.node);
                }
            }
        }
        nearest.map(|node| (reach, node.map(|node| self.names[node].as_str())))
    }
}

/// How far along the ray it meets the triangle, from either side.
fn hit(origin: Vec3, direction: Vec3, [a, b, c]: [Vec3; 3]) -> Option<f32> {
    let (first, second) = (b - a, c - a);
    let cross = direction.cross(second);
    let determinant = first.dot(cross);
    // Zero when the ray runs along the triangle, or the triangle has no area.
    if determinant.abs() < 1e-12 {
        return None;
    }
    let offset = origin - a;
    let u = offset.dot(cross) / determinant;
    let other = offset.cross(first);
    let v = direction.dot(other) / determinant;
    let distance = second.dot(other) / determinant;
    (u >= 0.0 && v >= 0.0 && u + v <= 1.0 && distance > 0.0).then_some(distance)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A square of side 2 facing along Z, at `z` in its node's space.
    fn square(node: Option<usize>, z: f32) -> Part {
        let at = |x, y| Vec3::new(x, y, z);
        Part {
            node,
            triangles: vec![
                [at(-1.0, -1.0), at(1.0, -1.0), at(1.0, 1.0)],
                [at(-1.0, -1.0), at(1.0, 1.0), at(-1.0, 1.0)],
            ],
        }
    }

    #[test]
    fn a_surface_blocks_only_what_is_behind_it() {
        let mesh = PickMesh {
            names: Vec::new(),
            parts: vec![square(None, 5.0)],
        };
        let at = |length| mesh.blocks(Vec3::ZERO, Vec3::Z, length, |_| Mat4::IDENTITY);
        assert!(at(6.0) && !at(4.0));
    }

    #[test]
    fn the_nearest_surface_names_the_node() {
        let mesh = PickMesh {
            names: vec!["lever".into(), "wall".into()],
            parts: vec![
                square(Some(1), 5.0),
                square(Some(0), 2.0),
                square(None, 9.0),
            ],
        };
        let rest = |_| Mat4::IDENTITY;
        assert_eq!(mesh.pick(Vec3::ZERO, Vec3::Z, 50.0, rest), Some("lever"));
        let nearest = |x| mesh.nearest(Vec3::X * x, Vec3::Z, 50.0, |node| Some(rest(node)));
        assert_eq!(nearest(0.0), Some((2.0, Some("lever"))));
        assert_eq!(nearest(3.0), None);
        // Without the lever, the wall behind it.
        let bare = |node| (node != Some(0)).then_some(Mat4::IDENTITY);
        assert_eq!(
            mesh.nearest(Vec3::ZERO, Vec3::Z, 50.0, bare),
            Some((5.0, Some("wall")))
        );
        // Behind, beside and beyond the reach.
        assert_eq!(mesh.pick(Vec3::ZERO, -Vec3::Z, 50.0, rest), None);
        assert_eq!(mesh.pick(Vec3::X * 3.0, Vec3::Z, 50.0, rest), None);
        assert_eq!(mesh.pick(Vec3::ZERO, Vec3::Z, 1.0, rest), None);
        // A lever that has moved aside shows what is behind it.
        let moved = |node| {
            if node == Some(0) {
                Mat4::from_translation(Vec3::X * 3.0)
            } else {
                Mat4::IDENTITY
            }
        };
        assert_eq!(mesh.pick(Vec3::ZERO, Vec3::Z, 50.0, moved), Some("wall"));
        assert_eq!(
            mesh.pick(Vec3::X * 3.0, Vec3::Z, 50.0, moved),
            Some("lever")
        );
    }
}

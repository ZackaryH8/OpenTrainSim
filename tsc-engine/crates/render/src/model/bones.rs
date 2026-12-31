//! What moves the corners of a skinned mesh (spec: `formats/geopcdx.md`, "Skinned meshes").

use std::sync::Arc;

use assets::Model;
use glam::{Mat3, Mat4, Vec3};

use super::{NodePose, Nodes, stretch};

/// One of the nodes that move a skinned mesh.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Bone {
    /// From the mesh's own space to the model. Without one it leaves the corners as they are.
    node: Option<usize>,
    /// A sphere around the corners it moves, in the mesh's own space. `None` if it moves none.
    around: Option<(Vec3, f32)>,
}

/// The bones of a draw, in the order its corners number them.
pub(super) fn of_draw(model: &Model, draw: &assets::Draw) -> Arc<[Bone]> {
    let buffer = &model.vertex_buffers[draw.vertex_buffer];
    let range = draw.first_index as usize..(draw.first_index + draw.index_count) as usize;
    let mut boxes = vec![(Vec3::INFINITY, Vec3::NEG_INFINITY); draw.bones.len()];
    for &index in &model.indices[range] {
        let at = (draw.base_vertex + index) as usize;
        let (Some(vertex), Some(influence)) = (buffer.vertices.get(at), buffer.skin.get(at)) else {
            continue;
        };
        for (bone, weight) in influence.bones.into_iter().zip(influence.weights) {
            if let Some((min, max)) = boxes.get_mut(usize::from(bone)).filter(|_| weight > 0.0) {
                let point = Vec3::from(vertex.position);
                (*min, *max) = (min.min(point), max.max(point));
            }
        }
    }
    let bones = draw.bones.iter().zip(boxes);
    bones
        .map(|(&node, (min, max))| Bone {
            node,
            around: (min.x <= max.x).then(|| ((min + max) / 2.0, min.distance(max) / 2.0)),
        })
        .collect()
}

/// Adds the matrix of each bone to `list`, from the mesh to the space that `place` takes the model
/// to, and gives the centre and radius of a sphere there around all that they move.
pub(crate) fn pose(
    bones: &[Bone],
    nodes: &Nodes,
    pose: Option<&NodePose>,
    place: &Mat4,
    list: &mut Vec<Mat4>,
) -> (Vec3, f32) {
    let (mut min, mut max) = (Vec3::INFINITY, Vec3::NEG_INFINITY);
    for bone in bones {
        let matrix = place * nodes.node_matrix(bone.node, pose);
        if let Some((centre, radius)) = bone.around {
            // A corner lies between where each of its bones would put it, so within the box.
            let centre = matrix.transform_point3(centre);
            let reach = Vec3::splat(radius * stretch(&Mat3::from_mat4(matrix)));
            (min, max) = (min.min(centre - reach), max.max(centre + reach));
        }
        list.push(matrix);
    }
    if min.x > max.x {
        return (place.w_axis.truncate(), 0.0);
    }
    ((min + max) / 2.0, min.distance(max) / 2.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Quat;

    #[test]
    fn the_sphere_follows_the_bones() {
        let transform = |name: &str| assets::Transform {
            name: name.to_owned(),
            parent: None,
            local: Mat4::IDENTITY.to_cols_array(),
        };
        let vertex = |x: f32| assets::Vertex {
            position: [x, 0.0, 0.0],
            normal: [0.0, 1.0, 0.0],
            uv: [[0.0; 2]; 4],
            tangent: [0.0; 3],
            colour: [255; 4],
        };
        let held = |bone| assets::Influence {
            bones: [bone, 0, 0, 0],
            weights: [1.0, 0.0, 0.0, 0.0],
        };
        let draw = assets::Draw {
            material: 0,
            transform: None,
            bones: vec![Some(0), Some(1), None],
            vertex_buffer: 0,
            base_vertex: 0,
            first_index: 0,
            index_count: 3,
            lod: Vec::new(),
            sort: None,
            collidable: true,
        };
        let model = Model {
            materials: Vec::new(),
            transforms: vec![transform("body"), transform("arm")],
            vertex_buffers: vec![assets::VertexBuffer {
                vertices: vec![vertex(0.0), vertex(1.0), vertex(2.0)],
                skin: vec![held(0), held(1), held(1)],
            }],
            indices: vec![0, 1, 2],
            draws: Vec::new(),
            min: [0.0; 3],
            max: [0.0; 3],
        };
        let bones = of_draw(&model, &draw);
        assert_eq!(bones[1].around, Some((Vec3::X * 1.5, 0.5)));
        assert_eq!(bones[2].around, None);

        // The arm, from pointing along X to pointing up.
        let nodes = Nodes::new(&model);
        let mut arm = nodes.rest_pose();
        let up = Quat::from_rotation_z(std::f32::consts::FRAC_PI_2);
        nodes.pose_node(&mut arm, "arm", None, Some(up), None);
        nodes.solve(&mut arm);
        let mut list = Vec::new();
        let place = Mat4::from_translation(Vec3::Z * 5.0);
        let (centre, radius) = pose(&bones, &nodes, Some(&arm), &place, &mut list);
        assert_eq!(list.len(), 3);
        let tip = list[1].transform_point3(Vec3::X * 2.0);
        assert!(tip.distance(Vec3::new(0.0, 2.0, 5.0)) < 1e-5, "{tip}");
        assert!(centre.distance(tip) <= radius + 1e-5);
        assert!(centre.distance(Vec3::Z * 5.0) <= radius + 1e-5);
    }
}

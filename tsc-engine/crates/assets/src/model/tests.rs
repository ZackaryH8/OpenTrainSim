use serz::Node;

use super::*;
use crate::testing::{
    blob, element, element_with_id, flag, float, floats, number, reference, text,
};

const VERTEX_TYPE: u32 = 1;
const MATERIAL: u32 = 2;
const CONTROLLER: u32 = 3;

/// The parts of a small model. Each test changes what it is about.
struct Parts {
    indices: Vec<u16>,
    material: Vec<Node>,
    material_class: &'static str,
    lod: Vec<f32>,
    parents: Vec<i32>,
    /// The matrix of each node, or none for the identity everywhere.
    matrices: Vec<[f32; 16]>,
    graph: Vec<Node>,
    /// Scrambles the blobs with this pack key before reading, and reads with `read_with`.
    scramble: Option<&'static [u8]>,
    read_with: Option<&'static [u8]>,
}

impl Default for Parts {
    fn default() -> Self {
        Self {
            indices: vec![0, 1, 2, 3],
            material: vec![],
            material_class: "cHcEffectMaterialDx",
            lod: vec![],
            parents: vec![-1, 0],
            matrices: vec![],
            graph: vec![drawn(strip(2, 0), Some(1))],
            scramble: None,
            read_with: None,
        }
    }
}

impl Parts {
    fn read(self) -> Result<Model, Error> {
        let identity = std::array::from_fn::<f32, 16, _>(|i| if i % 5 == 0 { 1.0 } else { 0.0 });
        let total = self.parents.len();
        let mut material = self.material;
        material.push(reference("VertexType", VERTEX_TYPE));

        // Four vertices of position, normal and texture coordinate.
        let mut vertices: Vec<u8> = (0..32).flat_map(|i| (i as f32).to_le_bytes()).collect();
        let mut index_bytes: Vec<u8> = self.indices.iter().flat_map(|i| i.to_le_bytes()).collect();
        if let Some(key) = self.scramble {
            let mut stream = model_stream(key);
            stream.apply(&mut vertices);
            stream.apply(&mut index_bytes);
        }
        let vertex_type =
            element_with_id("cHcVertexTypeFVF", VERTEX_TYPE, vec![number("FVF", 274)]);
        let vertex_buffer = element(
            "cHcVertexBufferDx",
            vec![
                number("NumVertices", 4),
                element("VertexType", vec![vertex_type]),
                blob(vertices),
            ],
        );
        let index_buffer = element(
            "cHcIndexBufferDx",
            vec![
                number("NumIndices", self.indices.len() as i32),
                number("BytesPerIndex", 2),
                blob(index_bytes),
            ],
        );
        let data = element(
            "cHcGeometryVertexDataDx",
            vec![
                element("VertexBuffer", vec![vertex_buffer]),
                element("IndexBuffer", vec![index_buffer]),
            ],
        );
        let distances = self
            .lod
            .iter()
            .map(|&distance| float("", distance))
            .collect();
        let controller = element_with_id(
            "cHcGeometryLODController",
            CONTROLLER,
            vec![element("LOD", distances)],
        );
        let root = element(
            "cHcGeometry",
            vec![
                element("LODController", vec![controller]),
                element(
                    "Material",
                    vec![element_with_id(self.material_class, MATERIAL, material)],
                ),
                element(
                    "SourceLToPTransform",
                    (0..total)
                        .map(|node| floats("", self.matrices.get(node).unwrap_or(&identity)))
                        .collect(),
                ),
                element(
                    "TransformDependency",
                    self.parents
                        .iter()
                        .map(|&parent| number("", parent))
                        .collect(),
                ),
                element("TransformName", vec![text("", "node"); total]),
                element("Root", self.graph),
                element("VertexData", vec![data]),
            ],
        );
        let Node::Element(root) = root else {
            unreachable!()
        };
        from_root(&root, None).or_else(|error| match self.read_with {
            Some(key) => from_root(&root, Some(key)),
            None => Err(error),
        })
    }
}

fn primitives(kind: &str, primitives: i32, first: i32) -> Node {
    element(
        "cHcPrimitiveSetDescDx",
        vec![
            number("NumPrimitives", primitives),
            text("PrimitiveType", kind),
            number("VertexIndexBase", 0),
            number("IndexArrayStart", first),
        ],
    )
}

fn strip(triangles: i32, first: i32) -> Node {
    primitives("PRIMTYPE_TRIANGLESTRIP", triangles, first)
}

/// Geometry below a material node.
fn drawn(set: Node, transform: Option<i32>) -> Node {
    let mut geometry = vec![element("PrimitiveSetByDesc", vec![set])];
    geometry.extend(transform.map(|index| number("PrimaryTransformID", index)));
    element(
        "cHcSGNodeMaterial",
        vec![
            element("Child", vec![element("cHcGeometryNodeSameState", geometry)]),
            reference("Material", MATERIAL),
        ],
    )
}

fn corners(model: &Model) -> &[u32] {
    let draw = &model.draws[0];
    &model.indices[draw.first_index as usize..][..draw.index_count as usize]
}

#[test]
fn vertices_follow_the_fvf_layout() {
    let model = Parts::default().read().unwrap();
    let vertex = model.vertex_buffers[0].vertices[1];
    assert_eq!(vertex.position, [8.0, 9.0, 10.0]);
    assert_eq!(vertex.normal, [11.0, 12.0, 13.0]);
    assert_eq!(vertex.uv, [[14.0, 15.0], [0.0; 2], [0.0; 2], [0.0; 2]]);
    assert_eq!(vertex.colour, [255; 4]);
}

#[test]
fn known_fvf_numbers_have_the_sizes_in_the_spec() {
    let stride = |fvf| {
        fvf_layout(fvf)
            .unwrap()
            .iter()
            .map(|&(_, size)| size)
            .sum::<usize>()
    };
    assert_eq!([274, 266, 66].map(stride), [32, 32, 16]);
    // Three blend weights stand for the normal.
    assert!(fvf_layout(266).unwrap().contains(&(Part::Normal, 12)));
    assert!(fvf_layout(0x1000).is_err());
    // Named shaders use up to four sets; more are skipped.
    let sets = |fvf| {
        fvf_layout(fvf)
            .unwrap()
            .into_iter()
            .filter_map(|(part, _)| match part {
                Part::Uv(set) => Some(set),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(sets(0x502), [0, 1, 2, 3]);
    assert_eq!(fvf_layout(0x602).unwrap().len(), 7);
}

#[test]
fn strips_keep_their_winding_and_lose_empty_triangles() {
    assert_eq!(
        corners(&Parts::default().read().unwrap()),
        [0, 1, 2, 1, 3, 2]
    );

    let joined = Parts {
        indices: vec![0, 1, 2, 2, 3, 3, 1, 2],
        graph: vec![drawn(strip(6, 0), None)],
        ..Default::default()
    };
    assert_eq!(corners(&joined.read().unwrap()), [0, 1, 2, 3, 2, 1]);
}

#[test]
fn lists_are_kept_as_they_are() {
    let parts = Parts {
        graph: vec![drawn(primitives("PRIMTYPE_TRIANGLELIST", 1, 1), None)],
        ..Default::default()
    };
    assert_eq!(corners(&parts.read().unwrap()), [1, 2, 3]);
}

#[test]
fn a_missing_transform_is_the_first() {
    let parts = Parts {
        graph: vec![drawn(strip(2, 0), None)],
        ..Default::default()
    };
    assert_eq!(parts.read().unwrap().draws[0].transform, Some(0));
    assert_eq!(Parts::default().read().unwrap().draws[0].transform, Some(1));
}

#[test]
fn lod_children_past_the_distances_always_show() {
    let selector = element(
        "cHcSGNodeLODSelector",
        vec![
            element("Child", vec![drawn(strip(2, 0), None); 3]),
            reference("LODController", CONTROLLER),
            floats("Point", &[1.0, 2.0, 3.0, 1.0]),
        ],
    );
    let model = Parts {
        lod: vec![100.0, 500.0],
        graph: vec![selector],
        ..Default::default()
    }
    .read()
    .unwrap();
    let range = |further_than, nearer_than, coarsest| LodRange {
        point: [1.0, 2.0, 3.0],
        transform: Some(0),
        further_than,
        nearer_than,
        coarsest,
    };
    let lods: Vec<_> = model.draws.iter().map(|draw| draw.lod.clone()).collect();
    assert_eq!(
        lods,
        [
            vec![range(None, 100.0, false)],
            vec![range(Some(100.0), 500.0, true)],
            vec![]
        ]
    );
}

#[test]
fn both_material_classes_say_which_sides_show() {
    let two_sided = |material_class, material| {
        let parts = Parts {
            material_class,
            material,
            ..Default::default()
        };
        parts.read().unwrap().materials[0].two_sided
    };
    assert!(!two_sided("cHcEffectMaterialDx", vec![]));
    assert!(two_sided(
        "cHcEffectMaterialDx",
        vec![flag("TwoSided", true)]
    ));
    assert!(two_sided("cHcExplicitStateMaterial", vec![]));
    assert!(!two_sided(
        "cHcExplicitStateMaterial",
        vec![flag("BackFaceCulled", true)]
    ));
}

#[test]
fn material_numbers_come_from_the_parameter_list() {
    let parameter = |name, number| {
        element(
            "cHcEffectMaterialDx::cFloatParam",
            vec![text("Name", name), float("Value", number)],
        )
    };
    let material = vec![
        element(
            "FloatParam",
            vec![
                parameter("SPECULARPOWER", 0.5),
                parameter("CUSTOMPARAM0", 64.0),
            ],
        ),
        text("AlphaTestType", "HC_ALPHATEST_GREATER"),
        number("AlphaRef", 127),
    ];
    let model = Parts {
        material,
        ..Default::default()
    }
    .read()
    .unwrap();
    let material = &model.materials[0];
    assert_eq!((material.specular_power, material.custom[0]), (0.5, 64.0));
    assert_eq!(material.alpha_test, Some(127));
    assert_eq!(material.blend, AlphaBlend::None);
    assert!(material.depth_write);
}

#[test]
fn animated_materials_scroll_and_change_textures() {
    let controller = |channel, u, v| {
        element(
            "cHcAnimatedMaterial::cUVControllerDesc",
            vec![
                number("UVChannel", channel),
                float("SpeedU", u),
                float("SpeedV", v),
            ],
        )
    };
    let animator = |frames: Vec<Node>| {
        element(
            "cHcAnimatedMaterial::cTextureAnimator",
            vec![
                number("StageIndex", 0),
                float("FrameRate", 9.0),
                element("Frame", frames),
            ],
        )
    };
    let read = |material| {
        let parts = Parts {
            material_class: "cHcAnimatedMaterial",
            material,
            ..Default::default()
        };
        parts.read().unwrap().materials.remove(0)
    };

    let material = read(vec![
        element(
            "UVController",
            vec![controller(1, 7.0, 7.0), controller(0, 0.5, -0.05)],
        ),
        element(
            "TextureAnimator",
            vec![animator(vec![text("", "fire_1"), text("", "fire_2")])],
        ),
    ]);
    assert_eq!(material.scroll, [0.5, -0.05]);
    let frames = material.frames.unwrap();
    assert_eq!(frames.per_second, 9.0);
    assert_eq!(frames.textures, ["fire_1", "fire_2"]);

    let still = read(vec![
        element("UVController", vec![]),
        element("TextureAnimator", vec![animator(vec![])]),
    ]);
    assert_eq!((still.scroll, still.frames), ([0.0; 2], None));
    assert!(still.animated);
}

#[test]
fn bad_references_are_errors() {
    let vertex_past_end = Parts {
        indices: vec![0, 1, 2, 4],
        ..Default::default()
    };
    assert!(matches!(
        vertex_past_end.read(),
        Err(Error::Inconsistent(_))
    ));
    let index_past_end = Parts {
        graph: vec![drawn(strip(3, 0), None)],
        ..Default::default()
    };
    assert!(matches!(index_past_end.read(), Err(Error::Inconsistent(_))));
    let no_such_transform = Parts {
        graph: vec![drawn(strip(2, 0), Some(2))],
        ..Default::default()
    };
    assert!(matches!(
        no_such_transform.read(),
        Err(Error::Inconsistent(_))
    ));
    for parents in [vec![1, 0], vec![0], vec![5], vec![-2]] {
        let parts = Parts {
            parents,
            ..Default::default()
        };
        assert!(matches!(parts.read(), Err(Error::Inconsistent(_))));
    }
    assert_eq!(read_model(&[]), Err(Error::Empty));
}

#[test]
fn scrambled_blobs_are_read_with_the_pack_key() {
    let plain = Parts::default().read().unwrap();
    let key: &[u8] = b"pack key";
    let model = Parts {
        scramble: Some(key),
        read_with: Some(key),
        ..Parts::default()
    }
    .read()
    .unwrap();
    assert_eq!(model, plain);
}

#[test]
fn scrambled_blobs_need_the_right_key() {
    let wrong = Parts {
        scramble: Some(b"pack key"),
        read_with: Some(b"other key"),
        ..Parts::default()
    }
    .read();
    assert!(wrong.is_err());
    let none = Parts {
        scramble: Some(b"pack key"),
        ..Parts::default()
    }
    .read();
    assert!(none.is_err());
}

#[test]
fn plain_models_are_read_plain_even_with_a_key() {
    let model = Parts {
        read_with: Some(b"pack key"),
        ..Parts::default()
    }
    .read()
    .unwrap();
    assert_eq!(model, Parts::default().read().unwrap());
}

/// Scales by `size` and then moves by `shift` along X.
fn scaled(size: f32, shift: f32) -> [f32; 16] {
    let mut matrix = [0.0; 16];
    (matrix[0], matrix[5], matrix[10]) = (size, size, size);
    (matrix[12], matrix[15]) = (shift, 1.0);
    matrix
}

/// A mesh that hangs on `bones`.
fn skinned(bones: &[i32]) -> Node {
    let ids = bones.iter().map(|&bone| number("", bone)).collect();
    element(
        "cHcSGNodeBlendTransforms",
        vec![
            element("TransformID", ids),
            element("Child", vec![drawn(strip(2, 0), None)]),
        ],
    )
}

#[test]
fn a_skinned_mesh_in_centimetres_gets_the_scale_of_its_bones() {
    // Two bones of a mesh in centimetres, each with the node that takes the mesh to it.
    let read = |graph| {
        let parts = Parts {
            parents: vec![-1, 0, -1, 2],
            matrices: vec![
                scaled(1.0, 2.0),
                scaled(0.01, -2.0),
                scaled(2.0, 6.0),
                scaled(0.005, -3.0),
            ],
            graph,
            ..Parts::default()
        };
        parts.read().unwrap()
    };
    let model = read(vec![skinned(&[1, 3]), skinned(&[3])]);
    // One transform for both meshes, which is no bone's own, so that no bone carries them along.
    assert_eq!(model.transforms.len(), 5);
    assert!(model.draws.iter().all(|draw| draw.transform == Some(4)));
    let added = &model.transforms[4];
    assert_eq!(added.parent, None);
    let expected = scaled(0.01, 0.0);
    let mut near = added.local.iter().zip(expected);
    assert!(near.all(|(a, b)| (a - b).abs() < 1e-6), "{added:?}");
}

#[test]
fn a_skinned_mesh_in_metres_needs_no_transform() {
    for bones in [&[0, 1][..], &[], &[-1, 99]] {
        let parts = Parts {
            graph: vec![skinned(bones)],
            ..Parts::default()
        };
        let model = parts.read().unwrap();
        assert_eq!(
            (model.transforms.len(), model.draws[0].transform),
            (2, None)
        );
    }
}

#[test]
fn a_skinned_vertex_keeps_its_bones_and_weights() {
    let part = |usage: &str, kind: &str| {
        let kind = format!("D3DDECLTYPE_{kind}");
        let usage = format!("D3DDECLUSAGE_{usage}");
        element("part", vec![text("Usage", &usage), text("Type", &kind)])
    };
    let layout = |parts| {
        let node = element_with_id(
            "cHcVertexTypeDeclarationDx",
            VERTEX_TYPE,
            vec![element("Element", parts)],
        );
        let Node::Element(layout) = node else {
            unreachable!()
        };
        layout
    };
    let Node::Element(buffer) = element("buffer", vec![number("NumVertices", 1)]) else {
        unreachable!()
    };
    let weighted = vec![
        part("POSITION", "FLOAT3"),
        part("BLENDWEIGHT", "FLOAT4"),
        part("BLENDINDICES", "FLOAT4"),
    ];
    let values = [1.0, 2.0, 3.0, 0.75, 0.25, 0.0, 0.0, 21.0, 4.0, 0.0, 0.0_f32];
    let data: Vec<u8> = values.iter().flat_map(|v| v.to_le_bytes()).collect();
    let read = read_vertices(&buffer, &layout(weighted), &data).unwrap();
    let expected = Influence {
        bones: [21, 4, 0, 0],
        weights: [0.75, 0.25, 0.0, 0.0],
    };
    assert_eq!(read.skin, [expected]);

    let plain = layout(vec![part("POSITION", "FLOAT3")]);
    let read = read_vertices(&buffer, &plain, &data[..12]).unwrap();
    assert!(read.skin.is_empty());
}

/// `Collidable` is stored for a material or for the named object of a geometry node.
#[test]
fn a_material_or_named_object_lets_rays_through() {
    let of_material = |stored: Vec<Node>| {
        let parts = Parts {
            material: stored,
            ..Default::default()
        };
        parts.read().unwrap().draws[0].collidable
    };
    assert!(of_material(vec![]));
    assert!(of_material(vec![flag("Collidable", true)]));
    assert!(!of_material(vec![flag("Collidable", false)]));
    // The name does not matter.
    assert!(of_material(vec![text("Name", "NONCOLLIDABLE")]));

    let named = |collidable| {
        let object = element(
            "cHcNamedGeometryObject",
            vec![flag("Collidable", collidable)],
        );
        let geometry = vec![
            element("PrimitiveSetByDesc", vec![strip(2, 0)]),
            element("NamedObject", vec![object]),
        ];
        let node = element(
            "cHcSGNodeMaterial",
            vec![
                element("Child", vec![element("cHcGeometryNode", geometry)]),
                reference("Material", MATERIAL),
            ],
        );
        let parts = Parts {
            graph: vec![node],
            ..Default::default()
        };
        parts.read().unwrap().draws[0].collidable
    };
    assert!(named(true));
    assert!(!named(false));
}

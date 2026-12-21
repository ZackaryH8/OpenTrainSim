//! Track, roads and lofts: the outline of a section swept along a ribbon.

use std::collections::HashMap;

use assets::{AlphaBlend, Material, Model, Outline};
use glam::DVec3;
use world::{Curve, HeightPoint, Property, PropertyKind, Ribbon, TILE_SIZE, path_points};

use crate::scenery::{Loader, Object, Section};

/// How far the straight lines of the sweep may stray from the curve, in metres.
const TOLERANCE: f32 = 0.05;

/// A ribbon whose curves are in the tile being built.
pub struct Piece<'a> {
    pub curves: &'a [Curve],
    pub heights: &'a [HeightPoint],
    pub properties: &'a [Property],
}

impl<'a> Piece<'a> {
    pub fn new(ribbon: &'a Ribbon, curves: &'a [Curve]) -> Self {
        Self {
            curves,
            heights: &ribbon.heights,
            properties: &ribbon.properties,
        }
    }
}

/// Everything in the pieces, as one object standing at the tile's corner.
pub fn tile_object<'a>(
    loader: &Loader,
    tile: [i32; 2],
    pieces: impl IntoIterator<Item = Piece<'a>>,
) -> Option<Object> {
    let origin = DVec3::new(
        f64::from(tile[0]) * f64::from(TILE_SIZE),
        0.0,
        f64::from(tile[1]) * f64::from(TILE_SIZE),
    );
    let mut mesh = Mesh::default();
    for piece in pieces {
        for property in piece.properties {
            let PropertyKind::Section {
                blueprint,
                secondary,
                electrification,
                ..
            } = &property.kind
            else {
                continue;
            };
            let sections = [blueprint, secondary, electrification];
            for id in sections.into_iter().flatten() {
                if let Some(section) = loader.section(id) {
                    sweep(&mut mesh, &section, &piece, property, origin);
                }
            }
        }
    }
    let (model, folders) = mesh.finish()?;
    loader.mesh(&model, origin, &folders)
}

/// Triangles by material.
#[derive(Default)]
struct Mesh {
    /// Shader and textures, to the index in `parts`.
    index: HashMap<(String, Vec<String>), usize>,
    parts: Vec<Part>,
}

struct Part {
    material: Material,
    folder: String,
    vertices: Vec<assets::Vertex>,
    indices: Vec<u32>,
}

impl Mesh {
    fn part(&mut self, outline: &Outline, folder: &str) -> &mut Part {
        let key = (outline.shader.clone(), outline.textures.clone());
        let next = self.parts.len();
        let at = *self.index.entry(key).or_insert(next);
        if at == next {
            self.parts.push(Part {
                material: material(outline),
                folder: folder.to_owned(),
                vertices: Vec::new(),
                indices: Vec::new(),
            });
        }
        &mut self.parts[at]
    }

    /// The model, and the folder to look for each texture in.
    fn finish(self) -> Option<(Model, HashMap<String, String>)> {
        let mut model = Model {
            materials: Vec::new(),
            transforms: Vec::new(),
            vertex_buffers: vec![assets::VertexBuffer {
                vertices: Vec::new(),
            }],
            indices: Vec::new(),
            draws: Vec::new(),
            min: [f32::MAX; 3],
            max: [f32::MIN; 3],
        };
        let mut folders = HashMap::new();
        for part in self
            .parts
            .into_iter()
            .filter(|part| !part.indices.is_empty())
        {
            let buffer = &mut model.vertex_buffers[0].vertices;
            let base = buffer.len() as u32;
            for vertex in &part.vertices {
                for axis in 0..3 {
                    model.min[axis] = model.min[axis].min(vertex.position[axis]);
                    model.max[axis] = model.max[axis].max(vertex.position[axis]);
                }
            }
            buffer.extend(&part.vertices);
            model.draws.push(assets::Draw {
                material: model.materials.len(),
                transform: None,
                vertex_buffer: 0,
                base_vertex: base,
                first_index: model.indices.len() as u32,
                index_count: part.indices.len() as u32,
                lod: Vec::new(),
                sort: None,
            });
            model.indices.extend(&part.indices);
            for name in &part.material.textures {
                folders.insert(name.to_lowercase(), part.folder.clone());
            }
            model.materials.push(part.material);
        }
        (!model.draws.is_empty()).then_some((model, folders))
    }
}

fn material(outline: &Outline) -> Material {
    let see_through = outline.shader.to_lowercase().contains("trans");
    Material {
        name: outline.name.clone(),
        shader: outline.shader.clone(),
        textures: outline.textures.clone(),
        blend: if see_through {
            AlphaBlend::Blend
        } else {
            AlphaBlend::None
        },
        alpha_test: see_through.then_some(8),
        // Which way round the strips face depends on the section, so show both.
        two_sided: true,
        depth_write: true,
        visible: true,
        specular_power: 0.0,
        custom: [0.0; 6],
        scroll: [0.0; 2],
        frames: None,
    }
}

fn sweep(mesh: &mut Mesh, section: &Section, piece: &Piece, property: &Property, origin: DVec3) {
    let points = path_points(
        piece.curves,
        piece.heights,
        property.from,
        property.to,
        TOLERANCE,
    );
    if points.len() < 2 {
        return;
    }
    // Only the closest level of detail: the others are the same shapes, simpler.
    for outline in section.outlines.iter().filter(|o| o.visible[0] <= 0.0) {
        let part = mesh.part(outline, &section.folder);
        for segment in &outline.segments {
            let first = part.vertices.len() as u32;
            for point in &points {
                let [x, y, z] = point.position;
                let [dx, dz] = point.direction;
                // The right of the direction of travel, seen from above.
                let right = glam::Vec3::new(dz, 0.0, -dx);
                let ahead = glam::Vec3::new(dx, 0.0, dz);
                let centre = (DVec3::new(x, y, z) - origin).as_vec3();
                let v = if outline.stride > 0.0 {
                    point.at / outline.stride
                } else {
                    0.0
                };
                for end in 0..2 {
                    let [across, up] = segment.points[end];
                    let [normal_across, normal_up] = segment.normals[end];
                    let position = centre + right * across + glam::Vec3::Y * up;
                    let normal = right * normal_across + glam::Vec3::Y * normal_up;
                    part.vertices.push(assets::Vertex {
                        position: position.to_array(),
                        normal: normal.normalize_or_zero().to_array(),
                        uv: [[segment.u[end], v], [segment.u[end], v]],
                        tangent: ahead.to_array(),
                        colour: [255; 4],
                    });
                }
            }
            for step in 0..points.len() as u32 - 1 {
                let a = first + step * 2;
                // a, a + 1 are this point's ends; a + 2, a + 3 the next point's.
                part.indices.extend([a, a + 2, a + 1, a + 1, a + 2, a + 3]);
            }
        }
    }
}

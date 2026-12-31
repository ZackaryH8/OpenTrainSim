//! The triangles of a model on the GPU, packed so that each draw only costs what it uses.
//!
//! What every shader reads is in one buffer. Tangents and the further texture coordinates are each
//! in one of their own, which a model only has if one of its draws needs it.

use assets::Model;
use bytemuck::{Pod, Zeroable};

use super::{Look, PipelineKey, Shape};
use crate::renderer::Uploader;

/// What every draw uses of a vertex.
#[derive(Clone, Copy, Pod, Zeroable)]
#[repr(C)]
struct Corner {
    position: [f32; 3],
    /// The last is not used.
    normal: [i16; 4],
    colour: [u8; 4],
    uv: [f32; 2],
}

/// Which bones move a vertex.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Pod, Zeroable)]
#[repr(C)]
struct Hold {
    weights: [u16; 4],
    bones: [u8; 4],
}

/// The buffers after [`Corner`]'s, in the order of their slots.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Extra {
    Tangent,
    SecondUv,
    MoreUv,
    /// How much each bone moves it, and which.
    Skin,
}

impl Extra {
    const ALL: [Self; 4] = [Self::Tangent, Self::SecondUv, Self::MoreUv, Self::Skin];

    /// Whether what the pipeline draws depends on it.
    fn is_used_by(self, key: &PipelineKey) -> bool {
        match self {
            Self::Tangent => key.look == Look::Bumped || key.shape == Shape::Wire,
            Self::SecondUv => {
                matches!(key.look, Look::Bumped | Look::LightMapped | Look::Stages)
                    || !matches!(key.shape, Shape::Mesh | Shape::Skinned | Shape::Plant)
            }
            Self::MoreUv => key.look == Look::Stages,
            Self::Skin => key.shape == Shape::Skinned,
        }
    }

    const fn size(self) -> u64 {
        match self {
            Self::Tangent | Self::SecondUv => 8,
            Self::MoreUv => 16,
            Self::Skin => size_of::<Hold>() as u64,
        }
    }
}

/// Bytes that stand in for an extra the draw does not use: the same for every vertex.
pub(crate) const NOTHING: [u8; 16] = [0; 16];

/// The slot of the vertex buffer that has the instances. The model's come before and after it.
pub(crate) const INSTANCE_SLOT: usize = 1;

const CORNER_ATTRIBUTES: [wgpu::VertexAttribute; 4] = wgpu::vertex_attr_array![
    0 => Float32x3, 1 => Snorm16x4, 5 => Unorm8x4, 2 => Float32x2
];
const TANGENT_ATTRIBUTES: [wgpu::VertexAttribute; 1] = wgpu::vertex_attr_array![4 => Snorm16x4];
const SECOND_UV_ATTRIBUTES: [wgpu::VertexAttribute; 1] = wgpu::vertex_attr_array![3 => Float32x2];
const MORE_UV_ATTRIBUTES: [wgpu::VertexAttribute; 2] =
    wgpu::vertex_attr_array![11 => Float32x2, 12 => Float32x2];
const SKIN_ATTRIBUTES: [wgpu::VertexAttribute; 2] =
    wgpu::vertex_attr_array![13 => Unorm16x4, 14 => Uint8x4];

/// The layout of a model's vertex buffers for a pipeline: the first, and those after the
/// instances'. An extra it does not use stays at the one value of [`NOTHING`].
pub(crate) fn layouts(
    key: &PipelineKey,
) -> (
    wgpu::VertexBufferLayout<'static>,
    [wgpu::VertexBufferLayout<'static>; 4],
) {
    let layout = |array_stride, attributes| wgpu::VertexBufferLayout {
        array_stride,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes,
    };
    let extras = Extra::ALL.map(|extra| {
        let attributes: &'static [wgpu::VertexAttribute] = match extra {
            Extra::Tangent => &TANGENT_ATTRIBUTES,
            Extra::SecondUv => &SECOND_UV_ATTRIBUTES,
            Extra::MoreUv => &MORE_UV_ATTRIBUTES,
            Extra::Skin => &SKIN_ATTRIBUTES,
        };
        layout(
            if extra.is_used_by(key) {
                extra.size()
            } else {
                0
            },
            attributes,
        )
    });
    (
        layout(size_of::<Corner>() as u64, &CORNER_ATTRIBUTES),
        extras,
    )
}

/// Where a draw is in a [`Mesh`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Range {
    pub base_vertex: i32,
    pub first_index: u32,
    pub index_count: u32,
}

/// A model's triangles, before they go to the GPU.
#[derive(Default)]
struct Packed {
    corners: Vec<Corner>,
    tangents: Vec<[i16; 4]>,
    second_uvs: Vec<[f32; 2]>,
    more_uvs: Vec<[[f32; 2]; 2]>,
    holds: Vec<Hold>,
    indices: Vec<u32>,
    /// For each of the draws asked for.
    ranges: Vec<Range>,
}

impl Packed {
    /// Packs what `draws` need of the model: each a number in its list, with the pipelines that
    /// draw it.
    fn new(model: &Model, draws: &[(usize, Vec<PipelineKey>)]) -> Self {
        let uses = |extra: Extra| {
            let mut keys = draws.iter().flat_map(|(_, keys)| keys);
            keys.any(|key| extra.is_used_by(key))
        };
        let [tangents, second, more, skin] = Extra::ALL.map(uses);
        // Only their direction counts, but they have to fit; all alike, so that what lies between
        // two of them stays the same.
        let scale_of = |pick: fn(&assets::Vertex) -> [f32; 3]| {
            let vertices = model.vertex_buffers.iter().flat_map(|of| &of.vertices);
            let parts = vertices.flat_map(pick).filter(|part| part.is_finite());
            let most = parts.fold(0.0_f32, |most, part| most.max(part.abs()));
            if most > 1.001 { most.recip() } else { 1.0 }
        };
        let (normal_scale, tangent_scale) = (scale_of(|v| v.normal), scale_of(|v| v.tangent));

        let mut packed = Self::default();
        let mut starts = vec![None; model.vertex_buffers.len()];
        let mut placed: Vec<(std::ops::Range<usize>, u32)> = Vec::new();
        for &(number, _) in draws {
            let draw = &model.draws[number];
            let start = *starts[draw.vertex_buffer].get_or_insert_with(|| {
                let start = packed.corners.len() as u32;
                let vertices = &model.vertex_buffers[draw.vertex_buffer].vertices;
                packed.corners.extend(vertices.iter().map(|v| Corner {
                    position: v.position,
                    normal: small(v.normal, normal_scale),
                    colour: v.colour,
                    uv: v.uv[0],
                }));
                if tangents {
                    let found = vertices.iter().map(|v| small(v.tangent, tangent_scale));
                    packed.tangents.extend(found);
                }
                if second {
                    packed.second_uvs.extend(vertices.iter().map(|v| v.uv[1]));
                }
                if more {
                    let found = vertices.iter().map(|v| [v.uv[2], v.uv[3]]);
                    packed.more_uvs.extend(found);
                }
                if skin {
                    // Every buffer has its share, so that the places stay the same in all.
                    let held = &model.vertex_buffers[draw.vertex_buffer].skin;
                    packed.holds.extend((0..vertices.len()).map(|at| {
                        let influence = held.get(at).copied().unwrap_or_default();
                        let most = f32::from(u16::MAX);
                        Hold {
                            weights: influence.weights.map(|part| (part * most).round() as u16),
                            bones: influence.bones,
                        }
                    }));
                }
                start
            });
            // Two draws can be of the same triangles.
            let wanted = draw.first_index as usize..(draw.first_index + draw.index_count) as usize;
            let known = placed.iter().find(|(range, _)| *range == wanted);
            let first_index = known.map(|(_, at)| *at).unwrap_or_else(|| {
                let at = packed.indices.len() as u32;
                packed.indices.extend(&model.indices[wanted.clone()]);
                placed.push((wanted, at));
                at
            });
            packed.ranges.push(Range {
                base_vertex: (start + draw.base_vertex) as i32,
                first_index,
                index_count: draw.index_count,
            });
        }
        packed
    }
}

/// A direction in 16 bits a part. What is not a number becomes 0.
fn small(direction: [f32; 3], scale: f32) -> [i16; 4] {
    let most = f32::from(i16::MAX);
    let [x, y, z] = direction.map(|part| (part * scale * most).round().clamp(-most, most) as i16);
    [x, y, z, 0]
}

/// The triangles of a model on the GPU, which copies with other lettering share.
pub(crate) struct Mesh {
    corners: wgpu::Buffer,
    /// In the order of [`Extra::ALL`]: [`NOTHING`] where no draw needs it.
    extras: [wgpu::Buffer; 4],
    indices: wgpu::Buffer,
    index_format: wgpu::IndexFormat,
}

impl Mesh {
    /// The triangles that `draws` need, and where each draw is in them. `None` if there is no room.
    pub fn new(
        uploader: &Uploader,
        model: &Model,
        draws: &[(usize, Vec<PipelineKey>)],
    ) -> Option<(Self, Vec<Range>)> {
        let packed = Packed::new(model, draws);
        let vertex = |contents: &[u8]| match contents.is_empty() {
            true => Some(uploader.nothing.clone()),
            false => uploader.buffer("vertices", contents, wgpu::BufferUsages::VERTEX),
        };
        let extras = [
            vertex(bytemuck::cast_slice(&packed.tangents))?,
            vertex(bytemuck::cast_slice(&packed.second_uvs))?,
            vertex(bytemuck::cast_slice(&packed.more_uvs))?,
            vertex(bytemuck::cast_slice(&packed.holds))?,
        ];
        let index = |contents| uploader.buffer("indices", contents, wgpu::BufferUsages::INDEX);
        let short: Result<Vec<u16>, _> = packed.indices.iter().map(|&i| u16::try_from(i)).collect();
        let (indices, index_format) = match short {
            _ if packed.indices.is_empty() => (uploader.nothing.clone(), wgpu::IndexFormat::Uint16),
            Ok(short) => (
                index(bytemuck::cast_slice(&short))?,
                wgpu::IndexFormat::Uint16,
            ),
            Err(_) => (
                index(bytemuck::cast_slice(&packed.indices))?,
                wgpu::IndexFormat::Uint32,
            ),
        };
        let mesh = Self {
            corners: vertex(bytemuck::cast_slice(&packed.corners))?,
            extras,
            indices,
            index_format,
        };
        Some((mesh, packed.ranges))
    }

    /// No triangles at all.
    pub fn empty(uploader: &Uploader) -> Self {
        let nothing = || uploader.nothing.clone();
        Self {
            corners: nothing(),
            extras: std::array::from_fn(|_| nothing()),
            indices: nothing(),
            index_format: wgpu::IndexFormat::Uint16,
        }
    }

    /// Makes the next draws of the pass use these triangles, with a pipeline of `key`.
    pub fn set(&self, pass: &mut wgpu::RenderPass, key: &PipelineKey, nothing: &wgpu::Buffer) {
        pass.set_vertex_buffer(0, self.corners.slice(..));
        for (number, (extra, buffer)) in Extra::ALL.iter().zip(&self.extras).enumerate() {
            let buffer = if extra.is_used_by(key) {
                buffer
            } else {
                nothing
            };
            pass.set_vertex_buffer((INSTANCE_SLOT + 1 + number) as u32, buffer.slice(..));
        }
        pass.set_index_buffer(self.indices.slice(..), self.index_format);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Mark;
    use assets::AlphaBlend;

    fn key(look: Look, shape: Shape) -> PipelineKey {
        PipelineKey {
            look,
            shape,
            blend: AlphaBlend::None,
            depth_write: true,
            two_sided: false,
            cut_out: false,
            mark: Mark::Ignore,
            pass: 0,
            forward: false,
            faded: false,
        }
    }

    fn model() -> Model {
        let buffer = |count: usize| assets::VertexBuffer {
            vertices: (0..count)
                .map(|n| assets::Vertex {
                    position: [n as f32, 0.0, 0.0],
                    normal: [0.0, 1.0, 0.0],
                    tangent: [1.0, 0.0, 0.0],
                    uv: [[0.5; 2], [n as f32; 2], [2.0; 2], [3.0; 2]],
                    colour: [255; 4],
                })
                .collect(),
            skin: (0..count)
                .map(|n| assets::Influence {
                    bones: [n as u8, 0, 0, 0],
                    weights: [0.75, 0.25, 0.0, 0.0],
                })
                .collect(),
        };
        let draw = |vertex_buffer, first_index| assets::Draw {
            material: 0,
            transform: None,
            bones: Vec::new(),
            vertex_buffer,
            base_vertex: 1,
            first_index,
            index_count: 3,
            lod: Vec::new(),
            sort: None,
            collidable: true,
        };
        Model {
            materials: Vec::new(),
            transforms: Vec::new(),
            vertex_buffers: vec![buffer(10), buffer(4), buffer(5)],
            indices: (0..9).map(|n| n % 3).collect(),
            draws: vec![draw(0, 0), draw(1, 3), draw(2, 6), draw(2, 6)],
            min: [0.0; 3],
            max: [0.0; 3],
        }
    }

    #[test]
    fn only_what_is_drawn_is_packed() {
        let lit = vec![key(Look::Lit, Shape::Mesh)];
        // The first draw is of something that is never seen.
        let draws = [(1, lit.clone()), (2, lit.clone()), (3, lit)];
        let packed = Packed::new(&model(), &draws);
        assert_eq!(packed.corners.len(), 9);
        assert_eq!(packed.indices.len(), 6);
        let starts = packed.ranges.iter().map(|r| (r.base_vertex, r.first_index));
        assert_eq!(starts.collect::<Vec<_>>(), [(1, 0), (5, 3), (5, 3)]);
        assert!(packed.tangents.is_empty() && packed.second_uvs.is_empty());
    }

    #[test]
    fn extras_are_there_when_a_shader_reads_them() {
        let sizes = |look, shape| {
            let packed = Packed::new(&model(), &[(1, vec![key(look, shape)])]);
            [
                packed.tangents.len(),
                packed.second_uvs.len(),
                packed.more_uvs.len(),
            ]
        };
        assert_eq!(sizes(Look::Lit, Shape::Mesh), [0, 0, 0]);
        assert_eq!(sizes(Look::Bumped, Shape::Mesh), [4, 4, 0]);
        assert_eq!(sizes(Look::LightMapped, Shape::Mesh), [0, 4, 0]);
        assert_eq!(sizes(Look::Stages, Shape::Mesh), [0, 4, 4]);
        assert_eq!(sizes(Look::Unlit, Shape::FacingCamera), [0, 4, 0]);
        assert_eq!(sizes(Look::Wire, Shape::Wire), [4, 4, 0]);
    }

    #[test]
    fn a_skinned_draw_has_the_bones_of_each_corner() {
        let packed = Packed::new(&model(), &[(1, vec![key(Look::Lit, Shape::Skinned)])]);
        assert_eq!(packed.holds.len(), packed.corners.len());
        let expected = Hold {
            weights: [49151, 16384, 0, 0],
            bones: [2, 0, 0, 0],
        };
        assert_eq!(packed.holds[2], expected);
        let plain = Packed::new(&model(), &[(1, vec![key(Look::Lit, Shape::Mesh)])]);
        assert!(plain.holds.is_empty());
    }

    #[test]
    fn directions_keep_to_their_range() {
        assert_eq!(small([1.0, -1.0, 0.0], 1.0), [32767, -32767, 0, 0]);
        assert_eq!(small([f32::NAN, 5.0, -5.0], 1.0), [0, 32767, -32767, 0]);
        let mut long = model();
        long.vertex_buffers[1].vertices[0].normal = [0.0, 2.0, 0.0];
        let packed = Packed::new(&long, &[(1, vec![key(Look::Lit, Shape::Mesh)])]);
        let up = packed.corners.iter().map(|corner| corner.normal[1]);
        assert_eq!(up.collect::<Vec<_>>(), [32767, 16384, 16384, 16384]);
    }
}

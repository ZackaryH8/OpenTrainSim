//! The sky's meshes, textures, pipelines and draws.

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};
use wgpu::util::DeviceExt;

use super::{Layer, Sky, SkySprite, placed, turn};
use crate::renderer::{DEPTH_FORMAT, Uploader, layout};
use crate::texture::GpuTexture;

/// The layers of the dome's model, then the sun and the moon.
const PARTS: usize = 6;
const SUN: usize = 4;
const MOON: usize = 5;

#[derive(Clone, Copy, Pod, Zeroable)]
#[repr(C)]
struct Vertex {
    position: [f32; 3],
    normal: [f32; 3],
    uv: [f32; 2],
}

/// `Part` in `sky.wgsl`.
#[derive(Clone, Copy, Pod, Zeroable, Default)]
#[repr(C)]
struct Part {
    matrix: Mat4,
    normals: Mat4,
    /// A cloud layer's solidity; a sprite's direction and distance.
    extra: [f32; 4],
    /// A sprite's half size and half a texel across and down.
    sprite: [f32; 4],
}

/// `Sky` in `sky.wgsl`.
#[derive(Clone, Copy, Pod, Zeroable, Default)]
#[repr(C)]
struct Uniform {
    parts: [Part; PARTS],
    upper: [f32; 4],
    lower: [f32; 4],
    glare: [f32; 4],
    cloud: [f32; 4],
    sun: [f32; 3],
    glare_amount: f32,
    gradient_height: f32,
    fog_amount: f32,
    _padding: [f32; 2],
}

/// One draw of a layer.
struct Piece {
    layer: Layer,
    bind_group: wgpu::BindGroup,
    indices: std::ops::Range<u32>,
}

/// What the sky is drawn from.
pub(crate) struct SkyMeshes {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    /// In the order of [`Layer::ALL`].
    pieces: Vec<Piece>,
    /// The local matrices from each layer's node up to the root.
    nodes: [Vec<Mat4>; 4],
    uniform: wgpu::Buffer,
    sun: (wgpu::BindGroup, [f32; 4], f32),
    moon: (wgpu::BindGroup, [f32; 4], f32),
}

fn bindings(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    layout(
        device,
        "sky",
        &[
            wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
        ],
    )
}

impl SkyMeshes {
    /// Takes the dome's model. `textures` gives the picture of a material's texture name.
    pub fn new(
        uploader: &Uploader,
        model: &assets::Model,
        textures: &mut dyn FnMut(&str) -> Option<assets::Texture>,
        sun: &SkySprite,
        moon: &SkySprite,
    ) -> Self {
        let device = uploader.device();
        let layout = bindings(device);
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("sky"),
            size: size_of::<Uniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind = |texture: &GpuTexture| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("sky"),
                layout: &layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: uniform.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&texture.0),
                    },
                ],
            })
        };

        let (mut vertices, mut indices, mut pieces) = (Vec::new(), Vec::new(), Vec::new());
        let mut nodes: [Vec<Mat4>; 4] = Default::default();
        for (number, layer) in Layer::ALL.into_iter().enumerate() {
            let node = model
                .transforms
                .iter()
                .position(|transform| transform.name.eq_ignore_ascii_case(layer.node()));
            let mut at = node;
            while let Some(transform) = at.and_then(|at| model.transforms.get(at)) {
                nodes[number].push(Mat4::from_cols_array(&transform.local));
                at = transform.parent;
            }
            for draw in &model.draws {
                if node.is_none() || draw.transform != node {
                    continue;
                }
                let material = &model.materials[draw.material];
                let picture = material
                    .textures
                    .first()
                    .and_then(|name| textures(name))
                    .and_then(|texture| uploader.texture(&texture));
                // The dome's colours come from the blueprint; only clouds need their picture.
                if picture.is_none() && layer != Layer::Dome {
                    continue;
                }
                let first = indices.len() as u32;
                let base = vertices.len() as u32;
                let buffer = &model.vertex_buffers[draw.vertex_buffer].vertices;
                vertices.extend(buffer.iter().map(|vertex| Vertex {
                    position: vertex.position,
                    normal: vertex.normal,
                    uv: vertex.uv[0],
                }));
                let range =
                    draw.first_index as usize..(draw.first_index + draw.index_count) as usize;
                indices.extend(
                    model.indices[range]
                        .iter()
                        .map(|index| base + draw.base_vertex + index),
                );
                pieces.push(Piece {
                    layer,
                    bind_group: bind(picture.as_ref().unwrap_or(&uploader.white)),
                    indices: first..indices.len() as u32,
                });
            }
        }
        let sprite = |sprite: &SkySprite| {
            let picture = uploader.texture(&sprite.texture);
            let (width, height) = sprite
                .texture
                .mips
                .first()
                .map_or((1, 1), |mip| (mip.width, mip.height));
            // Without its picture it has no size, and so does not show.
            let half_size = picture.as_ref().map_or(0.0, |_| sprite.half_size);
            let size = [half_size, 0.5 / width as f32, 0.5 / height as f32, 0.0];
            (
                bind(picture.as_ref().unwrap_or(&uploader.white)),
                size,
                sprite.radius,
            )
        };
        let (sun, moon) = (sprite(sun), sprite(moon));
        let buffer = |label, contents, usage| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(label),
                contents,
                usage,
            })
        };
        Self {
            vertices: buffer(
                "sky vertices",
                bytemuck::cast_slice(&vertices),
                wgpu::BufferUsages::VERTEX,
            ),
            indices: buffer(
                "sky indices",
                bytemuck::cast_slice(&indices),
                wgpu::BufferUsages::INDEX,
            ),
            pieces,
            nodes,
            uniform,
            sun,
            moon,
        }
    }

    /// Takes the sky of the next frame.
    pub fn upload(&self, queue: &wgpu::Queue, sky: &Sky) {
        let pad = |[x, y, z]: [f32; 3]| [x, y, z, 0.0];
        let mut parts = [Part::default(); PARTS];
        let [wispy, thick, storm] = sky.cloud_alphas;
        let alphas = [1.0, storm, thick, wispy];
        for ((part, layer), alpha) in parts.iter_mut().zip(Layer::ALL).zip(alphas) {
            let matrix = placed(&self.nodes[layer as usize], turn(sky, layer));
            *part = Part {
                matrix,
                normals: matrix.inverse().transpose(),
                extra: [alpha, 0.0, 0.0, 0.0],
                sprite: [0.0; 4],
            };
        }
        for (index, towards, (_, size, radius)) in
            [(SUN, sky.sun, &self.sun), (MOON, sky.moon, &self.moon)]
        {
            let towards: Vec3 = towards.normalize_or_zero();
            parts[index].extra = towards.extend(*radius).to_array();
            parts[index].sprite = *size;
        }
        let uniform = Uniform {
            parts,
            upper: pad(sky.upper),
            lower: pad(sky.lower),
            glare: pad(sky.glare),
            cloud: pad(sky.cloud),
            sun: sky.sun.normalize_or_zero().to_array(),
            glare_amount: sky.glare_amount,
            gradient_height: sky.gradient_height,
            fog_amount: sky.fog_amount,
            _padding: [0.0; 2],
        };
        queue.write_buffer(&self.uniform, 0, bytemuck::bytes_of(&uniform));
    }
}

/// The pipelines of the sky, which fit any dome.
pub(crate) struct SkyPipelines {
    dome: wgpu::RenderPipeline,
    sprite: wgpu::RenderPipeline,
    cloud: wgpu::RenderPipeline,
}

fn source() -> &'static str {
    concat!(include_str!("../frame.wgsl"), include_str!("../sky.wgsl"))
}

impl SkyPipelines {
    pub fn new(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        frame_layout: &wgpu::BindGroupLayout,
        samples: u32,
    ) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("sky"),
            source: wgpu::ShaderSource::Wgsl(source().into()),
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("sky"),
            bind_group_layouts: &[Some(frame_layout), Some(&bindings(device))],
            immediate_size: 0,
        });
        let attributes = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2];
        let mesh = [Some(wgpu::VertexBufferLayout {
            array_stride: size_of::<Vertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &attributes,
        })];
        // Nothing is culled: the dome's triangles face outwards and are seen from inside.
        let make = |entries: [&str; 2], buffers: &[Option<wgpu::VertexBufferLayout>], blend| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(entries[1]),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(entries[0]),
                    compilation_options: Default::default(),
                    buffers,
                },
                primitive: Default::default(),
                // Behind everything: only where nothing has been drawn, leaving no depth.
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH_FORMAT,
                    depth_write_enabled: Some(false),
                    depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: wgpu::MultisampleState {
                    count: samples,
                    ..Default::default()
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(entries[1]),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend,
                        write_mask: wgpu::ColorWrites::COLOR,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let blend = Some(wgpu::BlendState::ALPHA_BLENDING);
        Self {
            dome: make(["vertex_dome", "fragment_dome"], &mesh, None),
            sprite: make(["vertex_sprite", "fragment_sprite"], &[], blend),
            cloud: make(["vertex_cloud", "fragment_cloud"], &mesh, blend),
        }
    }

    /// Draws `sky`, as uploaded to `meshes`, into a pass that has the frame bound.
    pub fn draw(&self, pass: &mut wgpu::RenderPass, meshes: &SkyMeshes, sky: &Sky) {
        pass.set_vertex_buffer(0, meshes.vertices.slice(..));
        pass.set_index_buffer(meshes.indices.slice(..), wgpu::IndexFormat::Uint32);
        let [wispy, thick, storm] = sky.cloud_alphas;
        for piece in meshes.pieces.iter().filter(|p| p.layer == Layer::Dome) {
            pass.set_pipeline(&self.dome);
            pass.set_bind_group(1, &piece.bind_group, &[]);
            pass.draw_indexed(piece.indices.clone(), 0, 0..1);
        }
        pass.set_pipeline(&self.sprite);
        for (index, (bind_group, ..)) in [(SUN, &meshes.sun), (MOON, &meshes.moon)] {
            pass.set_bind_group(1, bind_group, &[]);
            pass.draw(0..6, index as u32..index as u32 + 1);
        }
        for piece in &meshes.pieces {
            let alpha = match piece.layer {
                Layer::Dome => 0.0,
                Layer::Storm => storm,
                Layer::Thick => thick,
                Layer::Wispy => wispy,
            };
            if alpha == 0.0 {
                continue;
            }
            pass.set_pipeline(&self.cloud);
            pass.set_bind_group(1, &piece.bind_group, &[]);
            let number = piece.layer as u32;
            pass.draw_indexed(piece.indices.clone(), 0, number..number + 1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Also checks that the shader's uniform is laid out as [`Uniform`].
    #[test]
    fn the_sky_shader_is_valid() {
        let source = source();
        let module = wgpu::naga::front::wgsl::parse_str(source).unwrap_or_else(|e| {
            panic!("{}", e.emit_to_string(source));
        });
        let mut validator = wgpu::naga::valid::Validator::new(
            wgpu::naga::valid::ValidationFlags::all(),
            wgpu::naga::valid::Capabilities::all(),
        );
        validator.validate(&module).unwrap();
        let sky = module
            .types
            .iter()
            .find(|(_, ty)| ty.name.as_deref() == Some("Sky"))
            .unwrap()
            .1;
        let size = sky.inner.size(module.to_ctx());
        assert_eq!(size as usize, size_of::<Uniform>());
    }
}

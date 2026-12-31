//! The pipeline that draws the particles.

use bytemuck::Zeroable;

use super::{Drop, GpuKind, MAX_KINDS, Precipitation};
use crate::renderer::{DEPTH_FORMAT, Uploader, layout, multisample_state};
use crate::texture::GpuTexture;

/// The pipeline and what it draws with.
pub(crate) struct Particles {
    pipeline: wgpu::RenderPipeline,
    group_layout: wgpu::BindGroupLayout,
    kinds: wgpu::Buffer,
    /// Room for the drops, and how many there are.
    drops: Option<wgpu::Buffer>,
    count: u32,
    group: Option<wgpu::BindGroup>,
    picture: Option<GpuTexture>,
}

impl Particles {
    /// `samples` is the number of samples of each pixel of the scene.
    pub fn new(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        frame_layout: &wgpu::BindGroupLayout,
        samples: u32,
    ) -> Self {
        let group_layout = layout(
            device,
            "precipitation",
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
        );
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("precipitation"),
            source: wgpu::ShaderSource::Wgsl(
                concat!(
                    include_str!("../frame.wgsl"),
                    include_str!("../precipitation.wgsl")
                )
                .into(),
            ),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("precipitation"),
            bind_group_layouts: &[Some(frame_layout), Some(&group_layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("precipitation"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vertex"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: size_of::<Drop>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Uint32],
                })],
            },
            primitive: Default::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: multisample_state(samples),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fragment"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::COLOR,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let kinds = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("precipitation"),
            size: (size_of::<GpuKind>() * MAX_KINDS) as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            pipeline,
            group_layout,
            kinds,
            drops: None,
            count: 0,
            group: None,
            picture: None,
        }
    }

    /// The picture the drops are parts of.
    pub fn set_picture(&mut self, picture: Option<GpuTexture>) {
        self.picture = picture;
        self.group = None;
    }

    pub fn picture(&self) -> Option<GpuTexture> {
        self.picture.clone()
    }

    /// Takes the frame's drops.
    pub fn upload(&mut self, uploader: &Uploader, rain: Option<&Precipitation>) {
        let drops = rain.map_or(&[][..], |rain| &rain.drops);
        self.count = drops.len() as u32;
        let Some(rain) = rain.filter(|_| !drops.is_empty()) else {
            return;
        };
        let mut kinds = [GpuKind::zeroed(); MAX_KINDS];
        for (kind, given) in kinds.iter_mut().zip(&rain.kinds) {
            *kind = given.into();
        }
        let queue = &uploader.queue;
        queue.write_buffer(&self.kinds, 0, bytemuck::bytes_of(&kinds));
        let bytes: &[u8] = bytemuck::cast_slice(drops);
        let needed = bytes.len() as u64;
        let buffer = self.drops.take().filter(|had| had.size() >= needed);
        let buffer = buffer.unwrap_or_else(|| {
            uploader.device().create_buffer(&wgpu::BufferDescriptor {
                label: Some("drops"),
                size: needed.next_power_of_two(),
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        });
        queue.write_buffer(&buffer, 0, bytes);
        self.drops = Some(buffer);
        if self.group.is_none() {
            let picture = self.picture.as_ref().unwrap_or(&uploader.white);
            self.group = Some(
                uploader
                    .device()
                    .create_bind_group(&wgpu::BindGroupDescriptor {
                        label: Some("precipitation"),
                        layout: &self.group_layout,
                        entries: &[
                            wgpu::BindGroupEntry {
                                binding: 0,
                                resource: self.kinds.as_entire_binding(),
                            },
                            wgpu::BindGroupEntry {
                                binding: 1,
                                resource: wgpu::BindingResource::TextureView(&picture.0),
                            },
                        ],
                    }),
            );
        }
    }

    /// Draws them into the pass of the scene, which has the frame bound.
    pub fn draw(&self, pass: &mut wgpu::RenderPass) {
        let (Some(group), Some(drops)) = (&self.group, &self.drops) else {
            return;
        };
        if self.count == 0 {
            return;
        }
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(1, group, &[]);
        pass.set_vertex_buffer(0, drops.slice(..));
        pass.draw(0..6, 0..self.count);
    }
}

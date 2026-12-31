//! Tufts of grass and other plants on the ground: two crossed cards each, as the original's
//! `ProcFlora.fx` (spec: `terrain.md`, "Flora").

use bytemuck::{Pod, Zeroable};

use crate::renderer::{DEPTH_FORMAT, Uploader, layout, multisample_state};
use crate::texture::GpuTexture;

/// One tuft.
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
#[repr(C)]
pub struct Tuft {
    /// The middle of its foot relative to the camera, metres.
    pub place: [f32; 3],
    pub height: f32,
    /// From its middle to the edge of a card.
    pub half_width: f32,
    /// Radians.
    pub turn: f32,
    /// Multiplies the light.
    pub brightness: f32,
    /// From [`Tuft::look`].
    pub look: u32,
}

impl Tuft {
    /// `picture` is one of the sixteen of the texture, row by row. `sways` says for the top of the
    /// middle and of each edge which of [`Meadow::sways`] moves it, counted from 1, or 0.
    pub fn look(picture: u8, sways: [u8; 5]) -> u32 {
        let sways = (0..).zip(sways);
        let sways = sways.fold(0, |all, (at, sway)| all | u32::from(sway & 3) << (2 * at));
        u32::from(picture & 15) | sways << 4
    }
}

/// What grows around the camera in one frame.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Meadow {
    /// The furthest first.
    pub tufts: Vec<Tuft>,
    /// How far east and north the wind moves tops now, metres.
    pub sways: [[f32; 2]; 3],
}

/// The pipeline and what it draws with.
pub(crate) struct Flora {
    pipeline: wgpu::RenderPipeline,
    group_layout: wgpu::BindGroupLayout,
    sways: wgpu::Buffer,
    tufts: Option<wgpu::Buffer>,
    count: u32,
    group: Option<wgpu::BindGroup>,
    picture: Option<GpuTexture>,
}

impl Flora {
    /// `samples` is the number of samples of each pixel of the scene.
    pub fn new(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        frame_layout: &wgpu::BindGroupLayout,
        samples: u32,
    ) -> Self {
        let group_layout = layout(
            device,
            "flora",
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
            label: Some("flora"),
            source: wgpu::ShaderSource::Wgsl(
                concat!(include_str!("frame.wgsl"), include_str!("flora.wgsl")).into(),
            ),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("flora"),
            bind_group_layouts: &[Some(frame_layout), Some(&group_layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("flora"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vertex"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: size_of::<Tuft>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &wgpu::vertex_attr_array![
                        0 => Float32x3, 1 => Float32, 2 => Float32, 3 => Float32, 4 => Float32,
                        5 => Uint32
                    ],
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
        let sways = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("flora"),
            size: size_of::<[[f32; 4]; 4]>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            pipeline,
            group_layout,
            sways,
            tufts: None,
            count: 0,
            group: None,
            picture: None,
        }
    }

    /// The texture with sixteen pictures of plants.
    pub fn set_picture(&mut self, picture: Option<GpuTexture>) {
        self.picture = picture;
        self.group = None;
    }

    pub fn picture(&self) -> Option<GpuTexture> {
        self.picture.clone()
    }

    /// Takes the frame's tufts.
    pub fn upload(&mut self, uploader: &Uploader, meadow: Option<&Meadow>) {
        self.count = 0;
        let grown = meadow.filter(|meadow| !meadow.tufts.is_empty());
        let (Some(meadow), Some(picture)) = (grown, &self.picture) else {
            return;
        };
        self.count = meadow.tufts.len() as u32;
        let queue = &uploader.queue;
        // The first moves nothing.
        let mut sways = [[0.0_f32; 4]; 4];
        for (sway, [east, north]) in sways.iter_mut().skip(1).zip(meadow.sways) {
            [sway[0], sway[1]] = [east, north];
        }
        queue.write_buffer(&self.sways, 0, bytemuck::bytes_of(&sways));
        let bytes: &[u8] = bytemuck::cast_slice(&meadow.tufts);
        let needed = bytes.len() as u64;
        let buffer = self.tufts.take().filter(|had| had.size() >= needed);
        let buffer = buffer.unwrap_or_else(|| {
            uploader.device().create_buffer(&wgpu::BufferDescriptor {
                label: Some("tufts"),
                size: needed.next_power_of_two(),
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        });
        queue.write_buffer(&buffer, 0, bytes);
        self.tufts = Some(buffer);
        self.group.get_or_insert_with(|| {
            let device = uploader.device();
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("flora"),
                layout: &self.group_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: self.sways.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&picture.0),
                    },
                ],
            })
        });
    }

    /// Draws them into the pass of the scene, which has the frame bound.
    pub fn draw(&self, pass: &mut wgpu::RenderPass) {
        let (Some(group), Some(tufts)) = (&self.group, &self.tufts) else {
            return;
        };
        if self.count == 0 {
            return;
        }
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(1, group, &[]);
        pass.set_vertex_buffer(0, tufts.slice(..));
        pass.draw(0..24, 0..self.count);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_look_is_a_picture_and_five_sways() {
        let look = Tuft::look(13, [1, 2, 3, 0, 2]);
        assert_eq!(look, 13 | 0b10_00_11_10_01 << 4);
    }
}

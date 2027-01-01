//! Drawing the cloud layers into their picture.

use wgpu::util::{DeviceExt, TextureDataOrder};

use super::{CloudLayer, Form, GpuPiece, phase, squares};
use crate::renderer::{layout, picture};
use crate::sky::{Backdrops, OpenSkyParts};
use crate::texture::GpuTexture;

/// The clouds as the camera sees them, or its image in the water.
pub(crate) struct CloudPicture {
    /// The size of the screen it was made for.
    pub made_for: (u32, u32),
    pub view: wgpu::TextureView,
    /// For drawing it over the sky.
    pub group: wgpu::BindGroup,
}

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
pub(super) const SHADOW_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::R8Unorm;

impl CloudPicture {
    pub fn new(
        device: &wgpu::Device,
        skies: &Backdrops,
        sky: &OpenSkyParts,
        size: (u32, u32),
    ) -> Self {
        let half = (size.0.div_ceil(2).max(1), size.1.div_ceil(2).max(1));
        let view = picture(device, half, FORMAT, 1);
        let group = sky.bind(device, skies, &view);
        Self {
            made_for: size,
            view,
            group,
        }
    }
}

/// The pipelines of each form of cloud, for the camera and for shadows.
pub(crate) struct CloudPipelines {
    seen: [wgpu::RenderPipeline; 3],
    /// Veils have none.
    shadows: [wgpu::RenderPipeline; 2],
    layout: wgpu::BindGroupLayout,
    scatter: wgpu::TextureView,
}

pub(super) fn source() -> &'static str {
    concat!(
        include_str!("../frame.wgsl"),
        include_str!("../sky/terms.wgsl"),
        include_str!("../clouds.wgsl")
    )
}

impl CloudPipelines {
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        frame_layout: &wgpu::BindGroupLayout,
        skies: &Backdrops,
    ) -> Self {
        let map = |filterable| wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        };
        let buffer = |ty| wgpu::BindingType::Buffer {
            ty,
            has_dynamic_offset: false,
            min_binding_size: None,
        };
        let group_layout = layout(
            device,
            "clouds",
            &[
                buffer(wgpu::BufferBindingType::Uniform),
                buffer(wgpu::BufferBindingType::Storage { read_only: true }),
                map(true),
                map(false),
            ],
        );
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("clouds"),
            source: wgpu::ShaderSource::Wgsl(source().into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("clouds"),
            bind_group_layouts: &[
                Some(frame_layout),
                Some(skies.layout()),
                Some(&group_layout),
            ],
            immediate_size: 0,
        });
        let attributes = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x2, 2 => Uint32];
        let boards = [Some(wgpu::VertexBufferLayout {
            array_stride: size_of::<GpuPiece>() as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &attributes,
        })];
        let make = |vertex: &str, fragment: &str, format| {
            let buffers = if vertex == "vertex_heap" {
                &boards[..]
            } else {
                &[]
            };
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(fragment),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(vertex),
                    compilation_options: Default::default(),
                    buffers,
                },
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(fragment),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let [width, height] = phase::SIZE;
        let descriptor = wgpu::TextureDescriptor {
            label: Some("scattering"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba32Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        };
        let pixels = phase::pixels();
        let data = bytemuck::cast_slice(&pixels);
        let scatter =
            device.create_texture_with_data(queue, &descriptor, TextureDataOrder::LayerMajor, data);
        Self {
            seen: [
                make("vertex_heap", "fragment_heap", FORMAT),
                make("vertex_sheet", "fragment_deck", FORMAT),
                make("vertex_sheet", "fragment_veil", FORMAT),
            ],
            shadows: [
                make("vertex_heap", "fragment_heap_shadow", SHADOW_FORMAT),
                make("vertex_sheet", "fragment_deck_shadow", SHADOW_FORMAT),
            ],
            layout: group_layout,
            scatter: scatter.create_view(&Default::default()),
        }
    }

    /// The bind group of one layer.
    pub(super) fn bind(
        &self,
        device: &wgpu::Device,
        uniform: &wgpu::Buffer,
        heaps: &wgpu::Buffer,
        picture: &GpuTexture,
    ) -> wgpu::BindGroup {
        let entry = |binding, resource| wgpu::BindGroupEntry { binding, resource };
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("cloud layer"),
            layout: &self.layout,
            entries: &[
                entry(0, uniform.as_entire_binding()),
                entry(1, heaps.as_entire_binding()),
                entry(2, wgpu::BindingResource::TextureView(&picture.0)),
                entry(3, wgpu::BindingResource::TextureView(&self.scatter)),
            ],
        })
    }

    /// Draws `layers`, the farthest first, into `view`. `frame` is that of who looks, and `sky` the
    /// open sky's group. For `shadows` the sun does.
    pub fn draw(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        view: &wgpu::TextureView,
        [frame, sky]: [&wgpu::BindGroup; 2],
        layers: &[&CloudLayer],
        shadows: bool,
    ) {
        let clear = if shadows {
            wgpu::Color::WHITE
        } else {
            wgpu::Color::TRANSPARENT
        };
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("clouds"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(clear),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_bind_group(0, frame, &[]);
        pass.set_bind_group(1, sky, &[]);
        let layers = layers.iter().filter(|layer| layer.shades || !shadows);
        for layer in layers {
            pass.set_pipeline(match (layer.form, shadows) {
                (Form::Heaps, true) => &self.shadows[0],
                (_, true) => &self.shadows[1],
                (Form::Heaps, false) => &self.seen[0],
                (Form::Deck, false) => &self.seen[1],
                (Form::Veil, false) => &self.seen[2],
            });
            pass.set_bind_group(2, &layer.group, &[]);
            if layer.form != Form::Heaps {
                pass.draw(0..6 * squares(layer.form).pow(2), 0..1);
                continue;
            }
            pass.set_vertex_buffer(0, layer.pieces.slice(..));
            if shadows {
                // All are black, so their order does not matter.
                let all = layer.heaps.iter().map(|heap| heap.pieces.len() as u32);
                pass.draw(0..6, 0..all.sum());
                continue;
            }
            for number in &layer.order {
                let heap = &layer.heaps[*number as usize];
                let count = heap.pieces.len() as u32;
                pass.draw(0..6, heap.first..heap.first + count);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::GpuLayer;
    use super::*;

    /// Also checks that the shader's uniform is laid out as [`GpuLayer`].
    #[test]
    fn the_cloud_shader_is_valid() {
        let size = crate::sky::validated_size(source(), "Layer");
        assert_eq!(size, size_of::<GpuLayer>());
        assert_eq!(crate::sky::validated_size(source(), "Heap"), 32);
    }
}

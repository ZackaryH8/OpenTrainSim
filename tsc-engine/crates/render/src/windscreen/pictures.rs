//! The pictures of water on glass, and passes that draw all of one.

use super::{GRID, MAP, MAPS};
use crate::texture::GpuTexture;

pub(super) fn picture(
    device: &wgpu::Device,
    label: &str,
    size: (u32, u32),
    format: wgpu::TextureFormat,
    usage: wgpu::TextureUsages,
) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: size.0,
            height: size.1,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: usage | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
        texture_binding_view_dimension: None,
    })
}

/// How the water on each pane tilts, and last what glass shows that is none. They are filled once
/// a frame has been drawn.
pub(crate) fn maps(device: &wgpu::Device) -> [GpuTexture; MAPS] {
    std::array::from_fn(|_| {
        let usage = wgpu::TextureUsages::RENDER_ATTACHMENT;
        let map = picture(device, "water tilt", (GRID, GRID), MAP, usage);
        GpuTexture(map.create_view(&Default::default()).into())
    })
}

/// Begins a pass that draws all of `view`.
pub(super) fn over<'a>(
    encoder: &'a mut wgpu::CommandEncoder,
    view: &wgpu::TextureView,
    colour: wgpu::Color,
) -> wgpu::RenderPass<'a> {
    pass(encoder, view, wgpu::LoadOp::Clear(colour))
}

pub(super) fn pass<'a>(
    encoder: &'a mut wgpu::CommandEncoder,
    view: &wgpu::TextureView,
    load: wgpu::LoadOp<wgpu::Color>,
) -> wgpu::RenderPass<'a> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("windscreen"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load,
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    })
}

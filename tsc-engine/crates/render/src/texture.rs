//! Putting textures on the GPU, including solid colours and cube maps.

use std::sync::Arc;

use assets::{PixelFormat, Texture};
use wgpu::util::{DeviceExt, TextureDataOrder};

/// A texture on the GPU, which models can share.
#[derive(Debug, Clone)]
pub struct GpuTexture(pub(crate) Arc<wgpu::TextureView>);

impl GpuTexture {
    /// Whether nothing else shares it.
    pub fn is_unused(&self) -> bool {
        Arc::strong_count(&self.0) == 1
    }
}

/// Uploads a texture. `None` if the GPU cannot take it.
pub fn upload(device: &wgpu::Device, queue: &wgpu::Queue, texture: &Texture) -> Option<GpuTexture> {
    let first = texture.mips.first()?;
    let (width, height) = (first.width, first.height);
    let limit = device.limits().max_texture_dimension_2d;
    let blocks_fit = width.is_multiple_of(4) && height.is_multiple_of(4);
    if width > limit || height > limit || (texture.format.is_compressed() && !blocks_fit) {
        return None;
    }
    let mut data: Vec<u8> = texture
        .mips
        .iter()
        .flat_map(|mip| &mip.data)
        .copied()
        .collect();
    let format = match texture.format {
        PixelFormat::Dxt1 => wgpu::TextureFormat::Bc1RgbaUnorm,
        PixelFormat::Dxt3 => wgpu::TextureFormat::Bc2RgbaUnorm,
        PixelFormat::Dxt5 => wgpu::TextureFormat::Bc3RgbaUnorm,
        PixelFormat::Bgra8 => wgpu::TextureFormat::Bgra8Unorm,
        PixelFormat::Bgrx8 => {
            data.iter_mut()
                .skip(3)
                .step_by(4)
                .for_each(|alpha| *alpha = 255);
            wgpu::TextureFormat::Bgra8Unorm
        }
    };
    let mips = u32::try_from(texture.mips.len()).ok()?;
    let view = create(device, queue, (width, height), mips, format, &data);
    Some(GpuTexture(Arc::new(view)))
}

/// A texture of one colour.
pub fn solid(device: &wgpu::Device, queue: &wgpu::Queue, rgba: [u8; 4]) -> GpuTexture {
    let view = create(
        device,
        queue,
        (1, 1),
        1,
        wgpu::TextureFormat::Rgba8Unorm,
        &rgba,
    );
    GpuTexture(Arc::new(view))
}

/// A cube map as a view that shaders can sample in any direction.
pub fn cube(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    map: &assets::CubeMap,
) -> wgpu::TextureView {
    let descriptor = cube_descriptor(map.size, map.mips, wgpu::TextureFormat::Bc1RgbaUnorm);
    view_as_cube(device, queue, &descriptor, &map.data)
}

/// A cube of one colour, for when the game's picture is not at hand.
pub fn solid_cube(device: &wgpu::Device, queue: &wgpu::Queue, rgba: [u8; 4]) -> wgpu::TextureView {
    let descriptor = cube_descriptor(1, 1, wgpu::TextureFormat::Rgba8Unorm);
    view_as_cube(device, queue, &descriptor, &rgba.repeat(6))
}

fn cube_descriptor(
    size: u32,
    mip_level_count: u32,
    format: wgpu::TextureFormat,
) -> wgpu::TextureDescriptor<'static> {
    wgpu::TextureDescriptor {
        label: Some("cube map"),
        size: wgpu::Extent3d {
            width: size,
            height: size,
            depth_or_array_layers: 6,
        },
        mip_level_count,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
        texture_binding_view_dimension: None,
    }
}

fn view_as_cube(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    descriptor: &wgpu::TextureDescriptor,
    data: &[u8],
) -> wgpu::TextureView {
    device
        .create_texture_with_data(queue, descriptor, TextureDataOrder::LayerMajor, data)
        .create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::Cube),
            ..Default::default()
        })
}

fn create(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    (width, height): (u32, u32),
    mip_level_count: u32,
    format: wgpu::TextureFormat,
    data: &[u8],
) -> wgpu::TextureView {
    let descriptor = wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
        texture_binding_view_dimension: None,
    };
    device
        .create_texture_with_data(queue, &descriptor, TextureDataOrder::LayerMajor, data)
        .create_view(&wgpu::TextureViewDescriptor::default())
}

//! Putting textures on the GPU, including solid colours and cube maps.

use std::borrow::Cow;
use std::sync::Arc;

use assets::{Image, PixelFormat, Texture};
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

/// The mip levels to use so that a texture has at most `largest` pixels along a side, if it has
/// levels that small.
fn levels(texture: &Texture, largest: u32) -> &[Image] {
    let usable = |mip: &Image| {
        let blocks_fit = mip.width.is_multiple_of(4) && mip.height.is_multiple_of(4);
        blocks_fit || !texture.format.is_compressed()
    };
    let small = |mip: &Image| mip.width.max(mip.height) <= largest;
    let first = texture
        .mips
        .iter()
        .position(|mip| small(mip) || !usable(mip));
    let first = first.unwrap_or(texture.mips.len());
    // The level found, unless it is one too small to begin with or there is none.
    let fits = texture.mips.get(first).is_some_and(usable);
    &texture.mips[if fits { first } else { first.saturating_sub(1) }..]
}

/// Uploads a texture, with at most `largest` pixels along a side if it can be made smaller. `None`
/// if the GPU cannot take it.
pub fn upload(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    texture: &Texture,
    largest: u32,
) -> Option<GpuTexture> {
    let limit = device.limits().max_texture_dimension_2d;
    let mips = levels(texture, largest.min(limit));
    let first = mips.first()?;
    let (width, height) = (first.width, first.height);
    let blocks_fit = width.is_multiple_of(4) && height.is_multiple_of(4);
    if width > limit || height > limit || (texture.format.is_compressed() && !blocks_fit) {
        return None;
    }
    let format = match texture.format {
        PixelFormat::Dxt1 => wgpu::TextureFormat::Bc1RgbaUnorm,
        PixelFormat::Dxt3 => wgpu::TextureFormat::Bc2RgbaUnorm,
        PixelFormat::Dxt5 => wgpu::TextureFormat::Bc3RgbaUnorm,
        PixelFormat::Bgra8 => wgpu::TextureFormat::Bgra8Unorm,
        PixelFormat::Bgrx8 => wgpu::TextureFormat::Bgra8Unorm,
    };
    let gpu = device.create_texture(&wgpu::TextureDescriptor {
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        ..descriptor((width, height), u32::try_from(mips.len()).ok()?, format)
    });
    // Straight from the file's data: joining the levels first would copy it all once more.
    for (level, mip) in (0..).zip(mips) {
        let data = if texture.format == PixelFormat::Bgrx8 {
            Cow::Owned(opaque(&mip.data))
        } else {
            Cow::Borrowed(mip.data.as_slice())
        };
        // Whole blocks, also where the picture is smaller than one.
        let size = gpu.size().mip_level_size(level, gpu.dimension());
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &gpu,
                mip_level: level,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &data,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(texture.format.bytes_per_row(size.width)),
                rows_per_image: Some(texture.format.rows(size.height)),
            },
            size.physical_size(format),
        );
    }
    let view = gpu.create_view(&wgpu::TextureViewDescriptor::default());
    Some(GpuTexture(Arc::new(view)))
}

/// Pixels of four bytes with the last, the alpha, full.
fn opaque(pixels: &[u8]) -> Vec<u8> {
    let mut pixels = pixels.to_vec();
    let alphas = pixels.iter_mut().skip(3).step_by(4);
    alphas.for_each(|alpha| *alpha = 255);
    pixels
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
    let descriptor = descriptor((width, height), mip_level_count, format);
    device
        .create_texture_with_data(queue, &descriptor, TextureDataOrder::LayerMajor, data)
        .create_view(&wgpu::TextureViewDescriptor::default())
}

fn descriptor(
    (width, height): (u32, u32),
    mip_level_count: u32,
    format: wgpu::TextureFormat,
) -> wgpu::TextureDescriptor<'static> {
    wgpu::TextureDescriptor {
        label: Some("texture"),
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
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texture(format: PixelFormat, sizes: &[(u32, u32)]) -> Texture {
        let mips = sizes.iter().map(|&(width, height)| Image {
            width,
            height,
            data: Vec::new(),
        });
        Texture {
            format,
            mips: mips.collect(),
        }
    }

    #[test]
    fn large_textures_begin_at_a_smaller_level() {
        let first = |format, sizes: &[(u32, u32)], largest| {
            let texture = texture(format, sizes);
            let first = &levels(&texture, largest)[0];
            (first.width, first.height)
        };
        let sizes = [(2048, 1024), (1024, 512), (512, 256)];
        let dxt = PixelFormat::Dxt1;
        assert_eq!(first(dxt, &sizes, u32::MAX), (2048, 1024));
        assert_eq!(first(dxt, &sizes, 1024), (1024, 512));
        // As small as it goes.
        assert_eq!(first(dxt, &sizes, 64), (512, 256));
        assert_eq!(first(dxt, &sizes[..1], 64), (2048, 1024));
        // A compressed texture has to begin with whole blocks.
        let thin = [(1024, 8), (512, 4), (256, 2)];
        assert_eq!(first(dxt, &thin, 256), (512, 4));
        assert_eq!(first(PixelFormat::Bgra8, &thin, 256), (256, 2));
    }
}

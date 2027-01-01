//! Keeps a picture drawn on the graphics card in a PNG file.

use std::fs::File;
use std::io::BufWriter;
use std::path::Path;

use crate::loader::Result;

/// Saves `texture`, which has 8 bits a channel, without its transparency.
pub fn save(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
    file: &Path,
) -> Result<()> {
    use wgpu::TextureFormat as Format;
    let turned = match texture.format() {
        Format::Rgba8Unorm | Format::Rgba8UnormSrgb => false,
        Format::Bgra8Unorm | Format::Bgra8UnormSrgb => true,
        other => return Err(format!("cannot save a picture of {other:?}").into()),
    };
    let extent = texture.size();
    let rows = read_back(device, queue, texture, extent)?;
    let mut encoder = png::Encoder::new(
        BufWriter::new(File::create(file)?),
        extent.width,
        extent.height,
    );
    encoder.set_color(png::ColorType::Rgb);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(&colours(&rows, extent.width, turned))?;
    writer.finish()?;
    Ok(())
}

/// The length of a row of `width` pixels as it is copied: a multiple of 256 bytes.
fn row_length(width: u32) -> u32 {
    (width * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT)
}

/// Red, green and blue of the pixels in `rows`. `turned`, they are stored blue first.
fn colours(rows: &[u8], width: u32, turned: bool) -> Vec<u8> {
    rows.chunks_exact(row_length(width) as usize)
        .flat_map(|row| row[..width as usize * 4].as_chunks::<4>().0)
        .flat_map(|&[a, g, b, _]| if turned { [b, g, a] } else { [a, g, b] })
        .collect()
}

fn read_back(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
    extent: wgpu::Extent3d,
) -> Result<Vec<u8>> {
    let bytes_per_row = row_length(extent.width);
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("read back"),
        size: u64::from(bytes_per_row) * u64::from(extent.height),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(bytes_per_row),
                rows_per_image: None,
            },
        },
        extent,
    );
    queue.submit([encoder.finish()]);
    let (sender, receiver) = std::sync::mpsc::channel();
    buffer
        .slice(..)
        .map_async(wgpu::MapMode::Read, move |result| {
            // The receiver is only gone if this function has already returned.
            let _ = sender.send(result);
        });
    device.poll(wgpu::PollType::wait_indefinitely())?;
    receiver.recv()??;
    Ok(buffer.get_mapped_range(..)?.to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_lose_their_padding_and_blue_comes_last() {
        let mut rows = vec![0; 512];
        rows[..4].copy_from_slice(&[1, 2, 3, 4]);
        rows[256..260].copy_from_slice(&[5, 6, 7, 8]);
        assert_eq!(colours(&rows, 1, false), [1, 2, 3, 5, 6, 7]);
        assert_eq!(colours(&rows, 1, true), [3, 2, 1, 7, 6, 5]);
    }
}

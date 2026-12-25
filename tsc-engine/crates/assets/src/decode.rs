//! Turns a texture into plain colours, for what is not drawn as a compressed texture.

use crate::{Image, PixelFormat, Texture};

impl Texture {
    /// The largest picture as red, green, blue and alpha bytes, row by row from the top. `None`
    /// if the data is too short for its size.
    pub fn rgba(&self) -> Option<Vec<u8>> {
        let image = self.mips.first()?;
        let (width, height) = (image.width as usize, image.height as usize);
        let mut out = vec![0; width.checked_mul(height)?.checked_mul(4)?];
        match self.format {
            PixelFormat::Bgra8 | PixelFormat::Bgrx8 => {
                let bytes = image.data.get(..out.len())?;
                for (to, &[b, g, r, a]) in out
                    .as_chunks_mut::<4>()
                    .0
                    .iter_mut()
                    .zip(bytes.as_chunks::<4>().0)
                {
                    let solid = self.format == PixelFormat::Bgrx8;
                    *to = [r, g, b, if solid { 255 } else { a }];
                }
            }
            format => blocks(format, image, &mut out)?,
        }
        Some(out)
    }
}

/// Unpacks 4 × 4 blocks.
fn blocks(format: PixelFormat, image: &Image, out: &mut [u8]) -> Option<()> {
    let (width, height) = (image.width as usize, image.height as usize);
    let size = if format == PixelFormat::Dxt1 { 8 } else { 16 };
    let across = width.div_ceil(4);
    for index in 0..across * height.div_ceil(4) {
        let block = image.data.get(index * size..(index + 1) * size)?;
        let colours = colours(block[size - 8..].try_into().ok()?, format);
        let bits = u64::from_le_bytes(block[..8].try_into().ok()?);
        for (at, colour) in colours.into_iter().enumerate() {
            let (x, y) = (index % across * 4 + at % 4, index / across * 4 + at / 4);
            if x >= width || y >= height {
                continue;
            }
            let mut pixel = colour;
            match format {
                PixelFormat::Dxt3 => pixel[3] = ((bits >> (at * 4)) & 15) as u8 * 17,
                PixelFormat::Dxt5 => pixel[3] = smooth_alpha(bits, at),
                _ => {}
            }
            let to = (y * width + x) * 4;
            out[to..to + 4].copy_from_slice(&pixel);
        }
    }
    Some(())
}

/// The sixteen colours of a block: two of 16 bits and a choice of 2 bits for each pixel.
fn colours(block: [u8; 8], format: PixelFormat) -> [[u8; 4]; 16] {
    let ends = [[block[0], block[1]], [block[2], block[3]]].map(u16::from_le_bytes);
    let [a, b] = ends.map(|packed| {
        let part = |shift: u16, bits: u16| {
            let most = (1 << bits) - 1;
            u32::from(packed >> shift & most) * 255 / u32::from(most)
        };
        [part(11, 5), part(5, 6), part(0, 5)]
    });
    let mix = |one: u32, other: u32| {
        let all = one + other;
        let [r, g, b] = [0, 1, 2].map(|i| ((a[i] * one + b[i] * other) / all) as u8);
        [r, g, b, 255]
    };
    // Only the plain format has blocks of three colours and nothing.
    let four = format != PixelFormat::Dxt1 || ends[0] > ends[1];
    let table = if four {
        [mix(1, 0), mix(0, 1), mix(2, 1), mix(1, 2)]
    } else {
        [mix(1, 0), mix(0, 1), mix(1, 1), [0; 4]]
    };
    let choices = u32::from_le_bytes([block[4], block[5], block[6], block[7]]);
    std::array::from_fn(|at| table[(choices >> (at * 2) & 3) as usize])
}

/// Two alphas, then a choice of 3 bits for each pixel among them and what lies between.
fn smooth_alpha(bits: u64, at: usize) -> u8 {
    let (a, b) = (bits as u8, (bits >> 8) as u8);
    let choice = (bits >> (16 + at * 3) & 7) as u32;
    let mix = |along: u32, steps: u32| {
        ((u32::from(a) * (steps - along) + u32::from(b) * along) / steps) as u8
    };
    match choice {
        0 => a,
        1 => b,
        n if a > b => mix(n - 1, 7),
        6 => 0,
        7 => 255,
        n => mix(n - 1, 5),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texture(format: PixelFormat, data: Vec<u8>) -> Texture {
        let (width, height) = (4, 4);
        Texture {
            format,
            mips: vec![Image {
                width,
                height,
                data,
            }],
        }
    }

    #[test]
    fn unpacks_blocks() {
        // Red and blue; the first pixel takes the second colour, the second a mix.
        let colour = [0x00, 0xF8, 0x1F, 0x00, 0b1001, 0, 0, 0];
        let plain = texture(PixelFormat::Dxt1, colour.to_vec()).rgba().unwrap();
        assert_eq!(plain[..4], [0, 0, 255, 255]);
        assert_eq!(plain[4..8], [170, 0, 85, 255]);
        assert_eq!(plain[8..12], [255, 0, 0, 255]);

        let mut data = vec![0x8F, 0, 0, 0, 0, 0, 0, 0];
        data.extend(colour);
        let stepped = texture(PixelFormat::Dxt3, data).rgba().unwrap();
        assert_eq!([stepped[3], stepped[7], stepped[11]], [255, 136, 0]);

        let mut data = vec![70, 0, 0b10_001, 0, 0, 0, 0, 0];
        data.extend(colour);
        let smooth = texture(PixelFormat::Dxt5, data).rgba().unwrap();
        assert_eq!([smooth[3], smooth[7], smooth[11]], [0, 60, 70]);
    }

    #[test]
    fn plain_pixels_and_short_data() {
        let bytes: Vec<u8> = [1, 2, 3, 4].repeat(16);
        let rgba = texture(PixelFormat::Bgra8, bytes.clone()).rgba().unwrap();
        assert_eq!(rgba[..4], [3, 2, 1, 4]);
        assert_eq!(texture(PixelFormat::Bgra8, bytes[..8].into()).rgba(), None);
        assert_eq!(texture(PixelFormat::Dxt5, bytes[..8].into()).rgba(), None);
    }
}

//! A flat picture in a `.dds` file, DXT1 or with four bytes a pixel, such as the game's
//! `dev/textures/detaillow.dds` and `dev/water.dds`.

use crate::{Error, Image, PixelFormat, Texture};

const HEADER: usize = 128;

/// The masks of red, green, blue and alpha in a pixel of [`PixelFormat::Bgra8`].
const BGRA: [u32; 4] = [0xff_0000, 0xff00, 0xff, 0xff00_0000];

/// Reads a picture, DXT1 or with four bytes a pixel, with its mip levels. Cube maps have [`read_cube_map`](crate::read_cube_map).
pub fn read_dds(bytes: &[u8]) -> Result<Texture, Error> {
    let header = bytes
        .get(..HEADER)
        .ok_or(Error::Inconsistent("DDS file is too short"))?;
    let word = |at: usize| u32::from_le_bytes(std::array::from_fn(|i| header[at + i]));
    let format = if &header[84..88] == b"DXT1" {
        PixelFormat::Dxt1
    } else if word(84) == 0 && word(88) == 32 && [92, 96, 100, 104].map(word) == BGRA {
        PixelFormat::Bgra8
    } else {
        return Err(Error::Inconsistent("not a DXT1 or BGRA DDS file"));
    };
    if &header[..4] != b"DDS " {
        return Err(Error::Inconsistent("not a DDS file"));
    }
    let (height, width, count) = (word(12), word(16), word(28).max(1));
    // `DDSCAPS2_CUBEMAP` and `DDSCAPS2_VOLUME`.
    if word(112) & 0x0002_0200 != 0 {
        return Err(Error::Inconsistent("not a flat picture"));
    }
    if !(4..=16384).contains(&width) || !(4..=16384).contains(&height) {
        return Err(Error::Inconsistent("DDS size out of range"));
    }
    let mut at = HEADER;
    let mut mips = Vec::new();
    for level in 0..count {
        let (w, h) = ((width >> level).max(1), (height >> level).max(1));
        let size = match format {
            PixelFormat::Dxt1 => w.div_ceil(4) as usize * h.div_ceil(4) as usize * 8,
            _ => w as usize * h as usize * 4,
        };
        let Some(data) = bytes.get(at..at + size) else {
            // Levels that are missing at the end are left out.
            break;
        };
        mips.push(Image {
            width: w,
            height: h,
            data: data.to_vec(),
        });
        at += size;
        if (w, h) == (1, 1) {
            break;
        }
    }
    if mips.is_empty() {
        return Err(Error::Inconsistent("DDS file is too short"));
    }
    Ok(Texture { format, mips })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(width: u32, height: u32, levels: u32, body: usize) -> Vec<u8> {
        let mut file = vec![0; HEADER];
        file[..4].copy_from_slice(b"DDS ");
        file[84..88].copy_from_slice(b"DXT1");
        for (at, value) in [(12, height), (16, width), (28, levels)] {
            file[at..at + 4].copy_from_slice(&value.to_le_bytes());
        }
        file.resize(HEADER + body, 5);
        file
    }

    #[test]
    fn reads_every_level() {
        // 8 × 8 is four blocks, 4 × 4 one, 2 × 2 and 1 × 1 one each.
        let texture = read_dds(&file(8, 8, 4, 4 * 8 + 3 * 8)).unwrap();
        let sizes: Vec<_> = texture
            .mips
            .iter()
            .map(|m| (m.width, m.data.len()))
            .collect();
        assert_eq!(sizes, [(8, 32), (4, 8), (2, 8), (1, 8)]);
        assert_eq!(texture.format, PixelFormat::Dxt1);
    }

    #[test]
    fn reads_plain_pixels() {
        let mut plain = file(4, 4, 3, 64 + 16 + 4);
        plain[84..88].fill(0);
        for (at, value) in [88, 92, 96, 100, 104]
            .into_iter()
            .zip([32].into_iter().chain(BGRA))
        {
            plain[at..at + 4].copy_from_slice(&value.to_le_bytes());
        }
        let texture = read_dds(&plain).unwrap();
        assert_eq!(texture.format, PixelFormat::Bgra8);
        let sizes: Vec<_> = texture.mips.iter().map(|m| m.data.len()).collect();
        assert_eq!(sizes, [64, 16, 4]);
    }

    #[test]
    fn a_cut_off_chain_keeps_the_levels_that_are_there() {
        let texture = read_dds(&file(8, 8, 4, 4 * 8 + 8)).unwrap();
        assert_eq!(texture.mips.len(), 2);
        assert!(read_dds(&file(8, 8, 4, 10)).is_err());
    }

    #[test]
    fn other_files_are_refused() {
        let mut other = file(8, 8, 1, 32);
        other[84..88].copy_from_slice(b"DXT5");
        assert!(read_dds(&other).is_err());
        assert!(read_dds(b"DDS ").is_err());
    }
}

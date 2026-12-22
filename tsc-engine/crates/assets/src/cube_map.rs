//! A cube map in a `.dds` file, such as the game's `dev/cubemap.dds`.

use crate::Error;

/// Six square DXT1 faces (+X, −X, +Y, −Y, +Z, −Z), each with all its mip levels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CubeMap {
    /// Width and height of the largest level.
    pub size: u32,
    pub mips: u32,
    /// Face after face.
    pub data: Vec<u8>,
}

const HEADER: usize = 128;
/// `DDSCAPS2_CUBEMAP` and the six face bits.
const ALL_FACES: u32 = 0xFE00;

/// Reads a DXT1 cube map with all six faces.
pub fn read_cube_map(bytes: &[u8]) -> Result<CubeMap, Error> {
    let header = bytes
        .get(..HEADER)
        .ok_or(Error::Inconsistent("DDS file is too short"))?;
    let word = |at: usize| u32::from_le_bytes(std::array::from_fn(|i| header[at + i]));
    if &header[..4] != b"DDS " || &header[84..88] != b"DXT1" {
        return Err(Error::Inconsistent("not a DXT1 DDS file"));
    }
    let (height, size, mips) = (word(12), word(16), word(28).max(1));
    if word(112) & ALL_FACES != ALL_FACES || height != size {
        return Err(Error::Inconsistent("not a cube map with six faces"));
    }
    if !size.is_power_of_two() || !(4..=4096).contains(&size) || mips > size.ilog2() + 1 {
        return Err(Error::Inconsistent("unsupported cube map size"));
    }
    let face: usize = (0..mips)
        .map(|level| (size >> level).div_ceil(4).pow(2) as usize * 8)
        .sum();
    let data = bytes
        .get(HEADER..HEADER + 6 * face)
        .ok_or(Error::Inconsistent("DDS file is too short"))?;
    Ok(CubeMap {
        size,
        mips,
        data: data.to_vec(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_six_faces() {
        let mut file = vec![0; HEADER];
        file[..4].copy_from_slice(b"DDS ");
        file[84..88].copy_from_slice(b"DXT1");
        for (at, value) in [(12, 8_u32), (16, 8), (28, 2), (112, ALL_FACES)] {
            file[at..at + 4].copy_from_slice(&value.to_le_bytes());
        }
        // Four blocks, then one, for each face.
        file.resize(HEADER + 6 * 40, 7);
        let map = read_cube_map(&file).unwrap();
        assert_eq!((map.size, map.mips, map.data.len()), (8, 2, 240));
        assert!(read_cube_map(&file[..300]).is_err());
    }
}

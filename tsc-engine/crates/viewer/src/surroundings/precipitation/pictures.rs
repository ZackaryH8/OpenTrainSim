//! The library's pictures of drops and flakes (`data/SilverLining`), joined into one.

use std::path::Path;

use assets::{Image, PixelFormat, Texture};

/// How many pictures there are of a drop as it wobbles.
pub const OSCILLATIONS: usize = 10;

/// The sheet's size: fifty pictures of rain side by side, ten of sleet, and a flake.
const WIDTH: usize = 512;
const HEIGHT: usize = 128;
const DROP: usize = 8;
const FLAKE: usize = 32;
const SLEET: usize = 5 * OSCILLATIONS;
const FLAKE_AT: usize = (SLEET + OSCILLATIONS) * DROP;

/// Left, bottom, right and top of the flake in the sheet.
pub const SNOW: [f32; 4] = part(FLAKE_AT, FLAKE, FLAKE);

/// Half a pixel in from the sides, so that a neighbour does not show.
const fn part(left: usize, width: usize, height: usize) -> [f32; 4] {
    [
        (left as f32 + 0.5) / WIDTH as f32,
        (height as f32 - 0.5) / HEIGHT as f32,
        ((left + width) as f32 - 0.5) / WIDTH as f32,
        0.5 / HEIGHT as f32,
    ]
}

/// The part with a drop of rain, seen from one of five angles.
pub fn rain(view: usize, oscillation: usize) -> [f32; 4] {
    part((view * OSCILLATIONS + oscillation) * DROP, DROP, HEIGHT)
}

pub fn sleet(oscillation: usize) -> [f32; 4] {
    part((SLEET + oscillation) * DROP, DROP, HEIGHT)
}

pub struct Pictures {
    pub sheet: Texture,
    /// How bright each picture of rain is meant to be.
    pub brightness: [[f32; OSCILLATIONS]; 5],
}

impl Pictures {
    /// Those of the game in `root`. A picture that cannot be read stays clear.
    pub fn read(root: &Path) -> Self {
        let folder = root.join("data/SilverLining");
        let mut data = vec![0; WIDTH * HEIGHT * 4];
        let mut add = |name: String, left: usize, size: [usize; 2]| {
            let path = folder.join(&name);
            match std::fs::read(&path)
                .ok()
                .and_then(|bytes| tga(&bytes, size))
            {
                Some(rows) => {
                    for (y, row) in rows.chunks_exact(size[0] * 4).enumerate() {
                        data[(y * WIDTH + left) * 4..][..row.len()].copy_from_slice(row);
                    }
                }
                None => eprintln!("precipitation picture not read: {}", path.display()),
            }
        };
        for i in 0..SLEET {
            let (view, n) = (i / OSCILLATIONS * 20, i % OSCILLATIONS);
            add(
                format!("rain/cv{view}_osc{n}.TGA"),
                i * DROP,
                [DROP, HEIGHT],
            );
        }
        for n in 0..OSCILLATIONS {
            let left = (SLEET + n) * DROP;
            add(format!("sleet/cv0_osc{n}.TGA"), left, [DROP, HEIGHT]);
        }
        add("snow/Snowflake.TGA".to_owned(), FLAKE_AT, [FLAKE; 2]);

        let table = std::fs::read_to_string(folder.join("rain/normalized_env_max.txt"));
        Self {
            sheet: Texture {
                format: PixelFormat::Bgra8,
                mips: vec![Image {
                    width: WIDTH as u32,
                    height: HEIGHT as u32,
                    data,
                }],
            },
            brightness: brightness(&table.unwrap_or_default()),
        }
    }
}

/// A line for each angle with a number for each picture. 1 where there is none.
fn brightness(table: &str) -> [[f32; OSCILLATIONS]; 5] {
    let mut found = [[1.0; OSCILLATIONS]; 5];
    for (line, row) in table.lines().zip(&mut found) {
        for (word, value) in line.split_whitespace().zip(row) {
            *value = word.parse().unwrap_or(1.0);
        }
    }
    found
}

/// The pixels, blue first and from the top, of an uncompressed picture of this size with four
/// bytes a pixel.
fn tga(bytes: &[u8], [width, height]: [usize; 2]) -> Option<Vec<u8>> {
    let header: &[u8; 18] = bytes.first_chunk()?;
    let number = |at: usize| usize::from(u16::from_le_bytes([header[at], header[at + 1]]));
    let plain = header[1] == 0 && header[2] == 2 && header[16] == 32;
    if !plain || [number(12), number(14)] != [width, height] {
        return None;
    }
    let start = 18 + usize::from(header[0]);
    let pixels = bytes.get(start..start + width * height * 4)?;
    let rows = pixels.chunks_exact(width * 4);
    // Bit 5: the first row is the top one.
    Some(if header[17] & 0x20 == 0 {
        rows.rev().flatten().copied().collect()
    } else {
        pixels.to_vec()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(descriptor: u8) -> Vec<u8> {
        let mut bytes = vec![0; 18];
        (bytes[2], bytes[12], bytes[14]) = (2, 1, 2);
        (bytes[16], bytes[17]) = (32, descriptor);
        bytes.extend([1, 2, 3, 4, 5, 6, 7, 8]);
        bytes
    }

    #[test]
    fn a_picture_is_read_from_the_top() {
        assert_eq!(tga(&picture(8), [1, 2]), Some(vec![5, 6, 7, 8, 1, 2, 3, 4]));
        let from_top = tga(&picture(0x28), [1, 2]);
        assert_eq!(from_top, Some(vec![1, 2, 3, 4, 5, 6, 7, 8]));
        assert_eq!(tga(&picture(8), [2, 1]), None);
        assert_eq!(tga(&picture(8)[..20], [1, 2]), None);
        assert_eq!(tga(b"", [1, 2]), None);
    }

    #[test]
    fn the_table_may_be_short() {
        let found = brightness("0.5 0.25\n0.75\n");
        assert_eq!(found[0][..3], [0.5, 0.25, 1.0]);
        assert_eq!((found[1][0], found[4][9]), (0.75, 1.0));
    }

    #[test]
    fn the_parts_do_not_meet() {
        assert!(rain(4, 9)[2] < sleet(0)[0]);
        assert!(sleet(9)[2] < SNOW[0]);
        const { assert!(SNOW[2] <= 1.0) };
    }
}

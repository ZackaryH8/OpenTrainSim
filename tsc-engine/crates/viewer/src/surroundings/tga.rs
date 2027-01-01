//! Targa pictures of the kinds the library's folder has.

use std::path::Path;

use assets::{Image, PixelFormat, Texture};

/// The pixels, blue first and from the top, four bytes each, of a grey picture or one with 24 or
/// 32 bits for each pixel, packed or not.
pub(super) fn read(bytes: &[u8]) -> Option<Image> {
    let header: &[u8; 18] = bytes.first_chunk()?;
    let number = |at: usize| usize::from(u16::from_le_bytes([header[at], header[at + 1]]));
    let (width, height) = (number(12), number(14));
    let size = match (header[2] & 7, header[16]) {
        (2, 24) => 3,
        (2, 32) => 4,
        (3, 8) => 1,
        _ => return None,
    };
    let fits = (1..=8192).contains(&width) && (1..=8192).contains(&height);
    if header[1] != 0 || !fits {
        return None;
    }
    let packed = bytes.get(18 + usize::from(header[0])..)?;
    let count = width * height;
    let pixels = match header[2] {
        2 | 3 => packed.get(..count * size)?.to_vec(),
        10 | 11 => unpack(packed, count * size, size)?,
        _ => return None,
    };
    let whole = |pixel: &[u8]| match *pixel {
        [b, g, r] => [b, g, r, 255],
        [b, g, r, a] => [b, g, r, a],
        [grey, ..] => [grey, grey, grey, 255],
        [] => [0; 4],
    };
    let row = |row: &[u8]| -> Vec<u8> { row.chunks_exact(size).flat_map(whole).collect() };
    let rows = pixels.chunks_exact(width * size);
    // Bit 5: the first row is the top one.
    let data = if header[17] & 0x20 == 0 {
        rows.rev().flat_map(row).collect()
    } else {
        rows.flat_map(row).collect()
    };
    Some(Image {
        width: width as u32,
        height: height as u32,
        data,
    })
}

/// `length` bytes of pixels from runs of one pixel over and over and of different ones.
fn unpack(mut packed: &[u8], length: usize, size: usize) -> Option<Vec<u8>> {
    let mut pixels = Vec::with_capacity(length);
    while pixels.len() < length {
        let (&head, rest) = packed.split_first()?;
        let count = usize::from(head & 0x7F) + 1;
        let same = head & 0x80 != 0;
        let (run, rest) = rest.split_at_checked(if same { size } else { count * size })?;
        if same {
            pixels.extend(run.repeat(count));
        } else {
            pixels.extend_from_slice(run);
        }
        packed = rest;
    }
    pixels.truncate(length);
    Some(pixels)
}

/// The picture half as large, each pixel the mean of four.
fn halved(image: &Image) -> Image {
    let (width, height) = (image.width as usize, image.height as usize);
    let (w, h) = ((width / 2).max(1), (height / 2).max(1));
    let mut data = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        for x in 0..w {
            for channel in 0..4 {
                let at = |x: usize, y: usize| {
                    let (x, y) = (x.min(width - 1), y.min(height - 1));
                    u32::from(image.data[(y * width + x) * 4 + channel])
                };
                let (x, y) = (2 * x, 2 * y);
                let sum = at(x, y) + at(x + 1, y) + at(x, y + 1) + at(x + 1, y + 1);
                data.push((sum / 4) as u8);
            }
        }
    }
    Image {
        width: w as u32,
        height: h as u32,
        data,
    }
}

/// The picture in a file, with its smaller levels.
pub(super) fn texture(path: &Path) -> Option<Texture> {
    let image = std::fs::read(path).ok().and_then(|bytes| read(&bytes));
    let Some(image) = image else {
        eprintln!("picture not read: {}", path.display());
        return None;
    };
    let smaller = |image: &Image| (image.width.max(image.height) > 1).then(|| halved(image));
    Some(Texture {
        format: PixelFormat::Bgra8,
        mips: std::iter::successors(Some(image), smaller).collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(kind: u8, bits: u8, descriptor: u8, pixels: &[u8]) -> Vec<u8> {
        let mut bytes = vec![0; 18];
        (bytes[2], bytes[12], bytes[14]) = (kind, 1, 2);
        (bytes[16], bytes[17]) = (bits, descriptor);
        bytes.extend(pixels);
        bytes
    }

    fn data(bytes: &[u8]) -> Option<Vec<u8>> {
        read(bytes).map(|image| image.data)
    }

    #[test]
    fn a_picture_is_read_from_the_top() {
        let pixels = [1, 2, 3, 4, 5, 6, 7, 8];
        let upwards = picture(2, 32, 8, &pixels);
        assert_eq!(data(&upwards), Some(vec![5, 6, 7, 8, 1, 2, 3, 4]));
        assert_eq!(data(&picture(2, 32, 0x28, &pixels)), Some(pixels.to_vec()));
        assert_eq!(data(&upwards[..20]), None);
        assert_eq!(data(b""), None);
    }

    #[test]
    fn grey_and_packed_ones_are_read() {
        let grey = picture(3, 8, 0x20, &[9, 7]);
        assert_eq!(data(&grey), Some(vec![9, 9, 9, 255, 7, 7, 7, 255]));
        // One pixel twice, and two on their own.
        let run = picture(10, 24, 0x20, &[0x81, 1, 2, 3]);
        assert_eq!(data(&run), Some(vec![1, 2, 3, 255, 1, 2, 3, 255]));
        let own = picture(10, 24, 0x20, &[0x01, 1, 2, 3, 4, 5, 6]);
        assert_eq!(data(&own), Some(vec![1, 2, 3, 255, 4, 5, 6, 255]));
        assert_eq!(data(&own[..22]), None);
    }

    #[test]
    fn the_smaller_level_is_the_mean() {
        let image = Image {
            width: 2,
            height: 2,
            data: [[0; 4], [4; 4], [8; 4], [12; 4]].concat(),
        };
        assert_eq!(halved(&image).data, [6; 4]);
    }
}

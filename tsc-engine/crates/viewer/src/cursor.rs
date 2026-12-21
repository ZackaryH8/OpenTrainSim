//! The game's mouse pointers, `data/cursors/*.ani`. Only the first picture is used: the hand
//! cursors have no more.

use std::path::Path;

/// A pointer picture.
#[derive(Debug, PartialEq)]
pub struct Picture {
    pub width: u16,
    pub height: u16,
    /// The point of the picture that points.
    pub hotspot: [u16; 2],
    /// Red, green, blue, alpha, rows from the top.
    pub rgba: Vec<u8>,
}

pub fn read(path: &Path) -> Option<Picture> {
    parse(&std::fs::read(path).ok()?)
}

/// The first picture of an animated cursor file, if it has 32 bits a pixel.
fn parse(bytes: &[u8]) -> Option<Picture> {
    let icon = find_icon(bytes.get(12..)?)?;
    let short = |at: usize| Some(u16::from_le_bytes(*icon.get(at..)?.first_chunk()?));
    let long = |at: usize| Some(u32::from_le_bytes(*icon.get(at..)?.first_chunk()?) as usize);
    // Type 2 is a cursor. The first entry of its directory is at byte 6.
    if short(2)? != 2 || short(4)? == 0 {
        return None;
    }
    let hotspot = [short(10)?, short(12)?];
    let header = long(18)?;
    let width = u16::try_from(long(header + 4)?).ok()?;
    // The height counts the transparency mask below the picture too.
    let height = u16::try_from(long(header + 8)? / 2).ok()?;
    if short(header + 14)? != 32 || width == 0 || width > 256 || height == 0 || height > 256 {
        return None;
    }
    let start = header.checked_add(long(header)?)?;
    let row = usize::from(width) * 4;
    let pixels = icon.get(start..start.checked_add(row * usize::from(height))?)?;
    let rgba = pixels
        .chunks_exact(row)
        .rev()
        .flat_map(|row| row.as_chunks::<4>().0)
        .flat_map(|&[b, g, r, a]| [r, g, b, a])
        .collect();
    Some(Picture {
        width,
        height,
        hotspot,
        rgba,
    })
}

/// The contents of the first `icon` chunk among these RIFF chunks and their lists.
fn find_icon(mut chunks: &[u8]) -> Option<&[u8]> {
    while let Some((name, rest)) = chunks.split_first_chunk::<4>() {
        let (size, rest) = rest.split_first_chunk::<4>()?;
        let size = u32::from_le_bytes(*size) as usize;
        let body = rest.get(..size)?;
        match name {
            b"icon" => return Some(body),
            // A list's chunks follow its kind; read on into them.
            b"LIST" => chunks = body.get(4..)?,
            _ => chunks = rest.get(size + size % 2..)?,
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chunk(name: &[u8; 4], body: &[u8]) -> Vec<u8> {
        [name.as_slice(), &(body.len() as u32).to_le_bytes(), body].concat()
    }

    #[test]
    #[ignore = "needs the game's files"]
    fn reads_the_games_hands() {
        let home = std::env::var("HOME").unwrap();
        for name in ["cursor_handopen.ani", "cursor_handclose.ani"] {
            let path =
                format!("{home}/.steam/steam/steamapps/common/RailWorks/data/cursors/{name}");
            let picture = read(Path::new(&path)).expect(name);
            println!(
                "{name}: {}x{} at {:?}",
                picture.width, picture.height, picture.hotspot
            );
            assert!(picture.rgba.chunks(4).any(|pixel| pixel[3] == 255));
        }
    }

    #[test]
    fn reads_the_first_picture_the_right_way_up() {
        let mut icon = vec![0, 0, 2, 0, 1, 0, 1, 2, 0, 0, 0, 0, 0, 0];
        icon[10] = 0;
        icon.extend(0u32.to_le_bytes()); // size, not read
        icon.extend(22u32.to_le_bytes());
        for field in [40u32, 1, 4] {
            icon.extend(field.to_le_bytes());
        }
        icon.extend([1, 0, 32, 0]);
        icon.extend([0; 24]);
        // Bottom row first: blue below, red above.
        icon.extend([255, 0, 0, 255, 0, 0, 255, 128]);
        let list = [b"fram".as_slice(), &chunk(b"icon", &icon)].concat();
        let body = [
            b"ACON".as_slice(),
            &chunk(b"rate", &[6, 0, 0, 0]),
            &chunk(b"LIST", &list),
        ]
        .concat();
        let file = chunk(b"RIFF", &body);
        let picture = parse(&file).unwrap();
        assert_eq!((picture.width, picture.height), (1, 2));
        assert_eq!(picture.rgba, [255, 0, 0, 128, 0, 0, 255, 255]);
        for end in 0..file.len() {
            assert_eq!(parse(&file[..end]), None);
        }
    }
}

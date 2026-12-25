//! Reads a texture (`.TgPcDx`) into pixels in one of the game's block-compressed formats (spec: `formats/tgpcdx.md`).

use serz::Element;

use crate::Error;
use crate::tree::{Ids, blob, count, list, text};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PixelFormat {
    /// 4×4 blocks of 8 bytes.
    Dxt1,
    /// 4×4 blocks of 16 bytes, 4-bit alpha per pixel.
    Dxt3,
    /// 4×4 blocks of 16 bytes, interpolated alpha.
    Dxt5,
    /// Bytes in the order blue, green, red, alpha.
    Bgra8,
    /// Like [`Bgra8`](Self::Bgra8), but the alpha byte means nothing.
    Bgrx8,
}

impl PixelFormat {
    fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "HC_IMAGE_FORMAT_COMPRESSED" => Self::Dxt1,
            "HC_IMAGE_FORMAT_COMPRESSED_EXPL_ALPHA" => Self::Dxt3,
            "HC_IMAGE_FORMAT_COMPRESSED_INTERP_ALPHA" => Self::Dxt5,
            "HC_IMAGE_FORMAT_COLA8888" => Self::Bgra8,
            "HC_IMAGE_FORMAT_COL888" => Self::Bgrx8,
            _ => return None,
        })
    }

    /// Whether pixels are stored in 4×4 blocks.
    pub fn is_compressed(self) -> bool {
        matches!(self, Self::Dxt1 | Self::Dxt3 | Self::Dxt5)
    }

    /// Bytes in one row of pixels, or one row of blocks.
    pub fn bytes_per_row(self, width: u32) -> u32 {
        match self {
            Self::Dxt1 => width.div_ceil(4) * 8,
            Self::Dxt3 | Self::Dxt5 => width.div_ceil(4) * 16,
            Self::Bgra8 | Self::Bgrx8 => width * 4,
        }
    }

    /// Rows of pixels, or rows of blocks.
    pub fn rows(self, height: u32) -> u32 {
        if self.is_compressed() {
            height.div_ceil(4)
        } else {
            height
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Texture {
    pub format: PixelFormat,
    /// Largest first, each half the size of the last. Never empty, and may stop before 1×1.
    pub mips: Vec<Image>,
}

/// Reads the first texture of a `.TgPcDx` file.
pub fn read_texture(bytes: &[u8]) -> Result<Texture, Error> {
    let document = serz::read(bytes)?.ok_or(Error::Empty)?;
    from_root(&document.root)
}

fn from_root(root: &Element) -> Result<Texture, Error> {
    if &*root.name != "cHcTextureGroup" {
        return Err(Error::WrongRoot(root.name.to_string()));
    }
    let ids = Ids::new(root);
    let texture = ids
        .object(root, "Texture")
        .ok_or(Error::Missing("Texture"))?;
    let data = ids.object(texture, "Data").ok_or(Error::Missing("Data"))?;
    let mip_list = list(data, "Mip").ok_or(Error::Missing("Mip"))?;

    let mut images = ids.objects(mip_list);
    let (format, first) = read_image(images.next().ok_or(Error::Missing("Mip"))?)?;
    let (mut width, mut height) = (first.width, first.height);
    let mut mips = vec![first];
    for element in images {
        if (width, height) == (1, 1) {
            break;
        }
        (width, height) = ((width / 2).max(1), (height / 2).max(1));
        let (mip_format, image) = read_image(element)?;
        // A level that does not fit the chain ends it; the ones before are still good.
        if mip_format != format || (image.width, image.height) != (width, height) {
            break;
        }
        mips.push(image);
    }
    Ok(Texture { format, mips })
}

fn read_image(element: &Element) -> Result<(PixelFormat, Image), Error> {
    let name = text(element, "Format").ok_or(Error::Missing("Format"))?;
    let format = PixelFormat::from_name(name).ok_or_else(|| Error::Unknown {
        field: "Format",
        value: name.to_owned(),
    })?;
    let size = |field| {
        let size = u32::try_from(count(element, field)?).unwrap_or(u32::MAX);
        if (1..=16384).contains(&size) {
            Ok(size)
        } else {
            Err(Error::Inconsistent("image size out of range"))
        }
    };
    let (width, height) = (size("Width")?, size("Height")?);
    let data = blob(element).ok_or(Error::Missing("image data"))?;
    let expected = format.bytes_per_row(width) as usize * format.rows(height) as usize;
    if data.len() != expected {
        return Err(Error::Inconsistent("image data does not match its size"));
    }
    Ok((
        format,
        Image {
            width,
            height,
            data: data.to_vec(),
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{blob, element, number, text};

    fn image(format: &str, size: u32, bytes: usize) -> serz::Node {
        element(
            "cHcImageDx",
            vec![
                text("Format", format),
                number("Width", size as i32),
                number("Height", size as i32),
                blob(vec![7; bytes]),
            ],
        )
    }

    fn read(mips: Vec<serz::Node>) -> Result<Texture, Error> {
        let data = element("cHcTextureData", vec![element("Mip", mips)]);
        let texture = element("cHcTexture", vec![element("Data", vec![data])]);
        let serz::Node::Element(root) =
            element("cHcTextureGroup", vec![element("Texture", vec![texture])])
        else {
            unreachable!()
        };
        from_root(&root)
    }

    const DXT1: &str = "HC_IMAGE_FORMAT_COMPRESSED";
    const DXT3: &str = "HC_IMAGE_FORMAT_COMPRESSED_EXPL_ALPHA";

    #[test]
    fn small_mips_still_fill_a_block() {
        let texture = read(vec![
            image(DXT1, 8, 32),
            image(DXT1, 4, 8),
            image(DXT1, 2, 8),
        ])
        .unwrap();
        assert_eq!(texture.format, PixelFormat::Dxt1);
        assert_eq!(
            texture.mips.iter().map(|mip| mip.width).collect::<Vec<_>>(),
            [8, 4, 2]
        );
    }

    #[test]
    fn colour_without_alpha_still_takes_four_bytes() {
        assert!(read(vec![image("HC_IMAGE_FORMAT_COL888", 2, 16)]).is_ok());
        assert!(read(vec![image("HC_IMAGE_FORMAT_COL888", 2, 12)]).is_err());
    }

    #[test]
    fn a_level_that_does_not_fit_ends_the_chain() {
        let wrong_size = read(vec![image(DXT3, 8, 64), image(DXT3, 8, 64)]).unwrap();
        assert_eq!(wrong_size.mips.len(), 1);
        let wrong_format = read(vec![image(DXT3, 8, 64), image(DXT1, 4, 8)]).unwrap();
        assert_eq!(wrong_format.mips.len(), 1);
    }

    #[test]
    fn bad_input_is_an_error() {
        assert_eq!(read(vec![]), Err(Error::Missing("Mip")));
        assert!(matches!(
            read(vec![image("JPEG", 4, 8)]),
            Err(Error::Unknown { .. })
        ));
        assert!(read(vec![image(DXT1, 0, 0)]).is_err());
        assert!(read(vec![image(DXT1, 8, 31)]).is_err());
        assert_eq!(read_texture(&[]), Err(Error::Empty));
    }
}

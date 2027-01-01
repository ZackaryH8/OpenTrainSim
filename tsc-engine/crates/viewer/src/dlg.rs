//! Reads the game's dialog layouts, `Dialogs/**/*.dlg` (spec: `formats/dlg.md`).

use crate::loader::Result;

/// Windows within windows; the game's own go five deep.
const DEEPEST: usize = 32;

/// What a part of a dialog is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    Window,
    Text,
    Button,
    /// A button that goes through its pictures, one after another.
    States,
    /// A slider's rail. Its button is the handle; `reach` is the value it has at the bottom.
    Rail {
        reach: f32,
    },
    /// A rail with a readout, from `low` at the bottom to `high` at the top.
    Slider,
    /// A readout that is dragged up or down to make its value go that way, the faster the further:
    /// its rail's value over the rail's height and `seconds`, each second.
    Drag {
        seconds: f32,
    },
    Other,
}

/// A picture of a part, placed from the part's corner.
#[derive(Debug, Clone, PartialEq)]
pub struct Sprite {
    pub style: u32,
    /// Left, top, right and bottom, as shares of the picture.
    pub uv: [f32; 4],
    pub texture: String,
    /// Left, top, width and height.
    pub area: [f32; 4],
}

/// A part of a dialog, placed from its parent's corner.
#[derive(Debug, Clone, PartialEq)]
pub struct Widget {
    pub kind: Kind,
    pub id: u32,
    pub style: u32,
    pub text: String,
    /// The number of the game's font; `u32::MAX` for the dialog's own.
    pub font: u32,
    pub area: [f32; 4],
    pub sprites: Vec<Sprite>,
    pub children: Vec<Widget>,
}

impl Widget {
    /// The child numbered `id`, at any depth.
    #[cfg(test)]
    pub fn find(&self, id: u32) -> Option<&Self> {
        self.children
            .iter()
            .find_map(|child| (child.id == id).then_some(child).or_else(|| child.find(id)))
    }
}

/// Reads a dialog: its outermost window.
pub fn read(bytes: &[u8]) -> Result<Widget> {
    let mut reader = Reader { bytes };
    reader.u8()?;
    reader.skip(8)?;
    let version = reader.u8()?;
    if version >= 4 {
        reader.u8()?;
    }
    if version >= 3 {
        reader.u32()?;
    }
    reader.text8()?;
    reader.control(0, Kind::Window)
}

/// Goes through the bytes from the front.
struct Reader<'a> {
    bytes: &'a [u8],
}

impl Reader<'_> {
    fn take<const N: usize>(&mut self) -> Result<[u8; N]> {
        let (taken, rest) = self
            .bytes
            .split_first_chunk::<N>()
            .ok_or("the dialog is cut short")?;
        self.bytes = rest;
        Ok(*taken)
    }

    fn skip(&mut self, count: usize) -> Result<()> {
        self.bytes = self.bytes.get(count..).ok_or("the dialog is cut short")?;
        Ok(())
    }

    fn u8(&mut self) -> Result<u8> {
        Ok(self.take::<1>()?[0])
    }

    fn u32(&mut self) -> Result<u32> {
        Ok(u32::from_le_bytes(self.take()?))
    }

    fn f32(&mut self) -> Result<f32> {
        Ok(f32::from_le_bytes(self.take()?))
    }

    fn length(&mut self) -> Result<usize> {
        Ok(usize::from(u16::from_le_bytes(self.take()?)))
    }

    fn text8(&mut self) -> Result<String> {
        let length = self.length()?;
        let text = self.bytes.get(..length).ok_or("the dialog is cut short")?;
        let text = text.iter().map(|&byte| char::from(byte)).collect();
        self.skip(length)?;
        Ok(text)
    }

    fn text16(&mut self) -> Result<String> {
        let length = self.length()?;
        let units = (0..length)
            .map(|_| Ok(u16::from_le_bytes(self.take()?)))
            .collect::<Result<Vec<_>>>()?;
        Ok(String::from_utf16_lossy(&units))
    }

    fn area(&mut self) -> Result<[f32; 4]> {
        self.u8()?;
        let mut area = [0.0; 4];
        for side in &mut area {
            *side = i32::from_le_bytes(self.take()?) as f32;
        }
        Ok(area)
    }

    fn sprite(&mut self) -> Result<Sprite> {
        let version = self.u8()?;
        let style = self.u32()?;
        let mut uv = [0.0; 4];
        for edge in &mut uv {
            *edge = self.f32()?;
        }
        // Its colour.
        self.u32()?;
        if version >= 3 {
            self.f32()?;
        }
        let texture = if self.u8()? != 0 {
            self.text8()?
        } else {
            String::new()
        };
        if version >= 4 {
            self.text8()?;
        }
        if version >= 5 {
            self.f32()?;
        }
        if version >= 6 {
            self.u8()?;
        }
        Ok(Sprite {
            style,
            uv,
            texture,
            area: self.area()?,
        })
    }

    fn window(&mut self, depth: usize, kind: Kind, font: u32) -> Result<Widget> {
        if depth > DEEPEST {
            return Err("the dialog's windows are too deep".into());
        }
        self.u8()?;
        // Its inset, origin, border and zoom.
        self.skip(4 + 8 + 8 + 4)?;
        let id = self.u32()?;
        let text = self.text16()?;
        let mut children = Vec::new();
        for _ in 0..self.u32()? {
            children.push(self.tagged(depth + 1)?);
        }
        let mut sprites = Vec::new();
        for _ in 0..self.u32()? {
            if self.take()? != *b"IRPS" {
                return Err("a dialog's picture is something else".into());
            }
            sprites.push(self.sprite()?);
        }
        let own = self.sprite()?;
        Ok(Widget {
            kind,
            id,
            style: own.style,
            text,
            font,
            area: own.area,
            sprites,
            children,
        })
    }

    fn control(&mut self, depth: usize, kind: Kind) -> Result<Widget> {
        self.u8()?;
        let font = self.u32()?;
        // The controls to go to in each direction.
        self.skip(8 * 4)?;
        self.window(depth, kind, font)
    }

    fn button(&mut self, depth: usize, kind: Kind) -> Result<Widget> {
        let version = self.u8()?;
        if version >= 3 {
            self.f32()?;
        }
        if version >= 2 {
            self.text8()?;
        }
        self.u32()?;
        self.control(depth, kind)
    }

    fn tagged(&mut self, depth: usize) -> Result<Widget> {
        let mut tag: [u8; 4] = self.take()?;
        tag.reverse();
        match &tag {
            b"WIND" => self.window(depth, Kind::Window, u32::MAX),
            b"BUTT" => self.button(depth, Kind::Button),
            b"MBTN" => self.button(depth, Kind::States),
            b"PBTN" => {
                self.skip(1 + 4)?;
                self.button(depth, Kind::Button)
            }
            b"STAT" => {
                if self.u8()? >= 2 {
                    self.u8()?;
                }
                self.u32()?;
                self.control(depth, Kind::Text)
            }
            b"SLID" => {
                // Two lows and the high across.
                self.skip(1 + 12)?;
                let reach = i32::from_le_bytes(self.take()?) as f32;
                self.control(depth, Kind::Rail { reach })
            }
            b"LBSL" => {
                self.skip(1 + 12)?;
                self.control(depth, Kind::Slider)
            }
            b"DRSL" => {
                self.skip(1 + 12)?;
                let seconds = self.f32()?;
                self.control(depth, Kind::Drag { seconds })
            }
            b"SCRO" => {
                self.u8()?;
                self.control(depth, Kind::Other)
            }
            b"CONT" => self.control(depth, Kind::Other),
            other => Err(format!("a dialog's {} is not known", other.escape_ascii()).into()),
        }
    }
}

/// Dialogs made by hand, for the tests.
#[cfg(test)]
pub mod test {
    use super::{Sprite, Widget};

    /// A part with nothing on it.
    pub fn widget(kind: super::Kind, id: u32, area: [f32; 4], children: Vec<Widget>) -> Widget {
        Widget {
            kind,
            id,
            style: 0,
            text: String::new(),
            font: 0,
            area,
            sprites: Vec::new(),
            children,
        }
    }

    fn text8(text: &str) -> Vec<u8> {
        let mut bytes = (text.len() as u16).to_le_bytes().to_vec();
        bytes.extend(text.bytes());
        bytes
    }

    fn area(area: [f32; 4]) -> Vec<u8> {
        let mut bytes = vec![1];
        bytes.extend(area.iter().flat_map(|&side| (side as i32).to_le_bytes()));
        bytes
    }

    pub fn sprite(sprite: &Sprite) -> Vec<u8> {
        let mut bytes = vec![6];
        bytes.extend(sprite.style.to_le_bytes());
        bytes.extend(sprite.uv.iter().flat_map(|edge| edge.to_le_bytes()));
        bytes.extend([0; 8]);
        bytes.push(1);
        bytes.extend(text8(&sprite.texture));
        bytes.extend(text8(""));
        bytes.extend([0; 5]);
        bytes.extend(area(sprite.area));
        bytes
    }

    /// The common part of every control, with its children and pictures already written.
    pub fn control(id: u32, text: &str, place: [f32; 4], parts: [&[Vec<u8>]; 2]) -> Vec<u8> {
        let mut bytes = vec![2];
        bytes.extend(7u32.to_le_bytes());
        bytes.extend([0; 32]);
        bytes.push(4);
        bytes.extend([0; 24]);
        bytes.extend(id.to_le_bytes());
        bytes.extend((text.len() as u16).to_le_bytes());
        bytes.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
        for part in parts {
            bytes.extend((part.len() as u32).to_le_bytes());
            bytes.extend(part.iter().flatten());
        }
        bytes.extend(sprite(&Sprite {
            style: 0x1000_0080,
            uv: [0.0; 4],
            texture: String::new(),
            area: place,
        }));
        bytes
    }

    /// A whole file of version 4.
    pub fn file(root: &[u8]) -> Vec<u8> {
        let mut bytes = vec![1];
        bytes.extend([0; 8]);
        bytes.extend([4, 0]);
        bytes.extend([255; 4]);
        bytes.extend(text8("Test"));
        bytes.extend(root);
        bytes
    }

    /// `tag` as it is stored, what its kind adds and the rest.
    pub fn tagged(tag: &str, adds: &[u8], rest: &[u8]) -> Vec<u8> {
        tag.bytes()
            .rev()
            .chain(adds.iter().copied())
            .chain(rest.iter().copied())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::test::{control, file, sprite, tagged};
    use super::*;

    fn picture() -> Sprite {
        Sprite {
            style: 0x3b,
            uv: [0.0, 0.25, 0.5, 1.0],
            texture: "Driving".into(),
            area: [1.0, 2.0, 3.0, 4.0],
        }
    }

    fn sample() -> Vec<u8> {
        let pictures = [tagged("SPRI", &[], &sprite(&picture()))];
        let horn = control(111, "Horn", [5.0, 53.0, 25.0, 25.0], [&[], &pictures]);
        // A push button: one number more than a button of version 3, whose sound has no name.
        let adds = [&[1, 0, 0, 128, 63, 3][..], &[0; 10]].concat();
        let horn = tagged("PBTN", &adds, &horn);
        let mut drag = vec![1];
        drag.extend(
            [0.0f32, 100.0, 1.0, 0.5]
                .iter()
                .flat_map(|n| n.to_le_bytes()),
        );
        let gear = control(103, "", [0.0, 0.0, 52.0, 48.0], [&[], &[]]);
        let gear = tagged("DRSL", &drag, &gear);
        file(&control(
            32,
            "",
            [0.0, 0.0, 380.0, 32.0],
            [&[horn, gear], &[]],
        ))
    }

    #[test]
    fn reads_parts_within_parts() {
        let dialog = read(&sample()).unwrap();
        assert_eq!((dialog.id, dialog.area[2]), (32, 380.0));
        let horn = dialog.find(111).unwrap();
        assert_eq!((horn.kind, horn.text.as_str()), (Kind::Button, "Horn"));
        assert_eq!((horn.font, horn.style), (7, 0x1000_0080));
        assert_eq!(horn.sprites, [picture()]);
        let gear = dialog.find(103).unwrap();
        assert_eq!(gear.kind, Kind::Drag { seconds: 0.5 });
        assert!(dialog.find(104).is_none());
    }

    #[test]
    fn a_file_cut_short_anywhere_is_an_error() {
        let whole = sample();
        for length in 0..whole.len() {
            assert!(read(&whole[..length]).is_err(), "{length} bytes");
        }
    }

    #[test]
    fn a_part_it_does_not_know_is_an_error() {
        let odd = tagged("ODDS", &[], &[]);
        let root = control(1, "", [0.0; 4], [&[odd], &[]]);
        assert!(read(&file(&root)).is_err());
    }

    #[test]
    fn windows_without_end_are_an_error() {
        let mut inner = control(1, "", [0.0; 4], [&[], &[]]);
        for _ in 0..40 {
            inner = control(1, "", [0.0; 4], [&[tagged("CONT", &[], &inner)], &[]]);
        }
        assert!(read(&file(&inner)).is_err());
    }
}

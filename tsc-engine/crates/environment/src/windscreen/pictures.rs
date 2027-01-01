//! The two pictures that tell of a pane: how the glass stands, and when a blade passes where.

use glam::{Vec2, Vec3};

/// A picture of 8 bits each of red, green, blue and alpha.
#[derive(Debug, Clone, PartialEq)]
pub struct Picture {
    size: [usize; 2],
    rgba: Vec<u8>,
}

impl Picture {
    /// `None` if it is empty or `rgba` is too short for its size.
    pub fn new(width: u32, height: u32, rgba: Vec<u8>) -> Option<Self> {
        let size = [width as usize, height as usize];
        let bytes = size[0].checked_mul(size[1])?.checked_mul(4)?;
        (bytes > 0 && rgba.len() >= bytes).then_some(Self { size, rgba })
    }

    /// Where the texel at `at` begins, or `None` outside the picture.
    fn index(&self, at: Vec2) -> Option<usize> {
        let [width, height] = self.size;
        if !(0.0..1.0).contains(&at.x) || !(0.0..1.0).contains(&at.y) {
            return None;
        }
        let x = ((at.x * width as f32) as usize).min(width - 1);
        let y = ((at.y * height as f32) as usize).min(height - 1);
        Some((y * width + x) * 4)
    }

    fn texel(&self, at: Vec2) -> Option<[u8; 4]> {
        let index = self.index(at)?;
        self.rgba.get(index..index + 4)?.try_into().ok()
    }
}

/// Which way the glass faces all over a texture (rules 3 and 4).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Glass(Option<Picture>);

impl Glass {
    /// Of a texture of normals in the vehicle's axes. Without one the glass is upright and takes
    /// up the whole texture.
    pub fn new(normals: Option<Picture>) -> Self {
        Self(normals)
    }

    /// Whether there is glass that water can be on.
    pub fn is_clear(&self, at: Vec2) -> bool {
        match &self.0 {
            Some(normals) => normals.texel(at).is_some_and(|texel| texel[3] == 255),
            None => (0.0..1.0).contains(&at.x) && (0.0..1.0).contains(&at.y),
        }
    }

    /// The part of `force`, in the vehicle's axes, that pushes along the glass, in texture
    /// coordinates: right and down as seen from inside.
    pub fn along(&self, at: Vec2, force: Vec3) -> Vec2 {
        let texel = self.0.as_ref().and_then(|normals| normals.texel(at));
        let normal = texel.map_or(Vec3::Z, |[x, y, z, _]| {
            let part = |byte: u8| f32::from(byte) / 127.5 - 1.0;
            Vec3::new(part(x), part(y), part(z)).normalize_or(Vec3::Z)
        });
        // Level glass has no down. Water stays on it.
        let down = (Vec3::NEG_Y - normal * -normal.y).normalize_or_zero();
        let right = normal.cross(down);
        Vec2::new(force.dot(right), force.dot(down))
    }
}

/// When a blade passes each place of a texture (rule 7).
#[derive(Debug, Clone, PartialEq)]
pub struct Mask {
    size: [usize; 2],
    times: Vec<u16>,
}

impl Mask {
    /// What a place has that the blade never gets to.
    const NEVER: u16 = u16::MAX;

    /// Those of blade A, in red and green, and of blade B, in blue and alpha. `None` for one that
    /// wipes nothing.
    pub fn read(picture: &Picture) -> [Option<Self>; 2] {
        [0, 2].map(|first| {
            let (texels, _) = picture.rgba.as_chunks::<4>();
            let times: Vec<_> = texels
                .iter()
                .map(|texel| u16::from_le_bytes([texel[first], texel[first + 1]]))
                .collect();
            let wipes = times.iter().any(|&time| time != Self::NEVER);
            wipes.then_some(Self {
                size: picture.size,
                times,
            })
        })
    }

    /// How far the blade has got when it passes, 0 to 1.
    pub fn passed_at(&self, at: Vec2) -> Option<f32> {
        let [width, height] = self.size;
        let x = ((at.x * width as f32) as usize).min(width - 1);
        let y = ((at.y * height as f32) as usize).min(height - 1);
        let time = *self.times.get(y * width + x)?;
        (time != Self::NEVER).then(|| f32::from(Self::NEVER - time) / f32::from(Self::NEVER - 1))
    }
}

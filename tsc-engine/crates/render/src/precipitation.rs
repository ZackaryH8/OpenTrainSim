//! Falling rain and snow: a flat picture for each drop, of a few kinds.

use bytemuck::{Pod, Zeroable};
use glam::Vec3;

pub(crate) use draw::Particles;

mod draw;

/// The most kinds of drop a frame can have.
pub const MAX_KINDS: usize = 160;

/// One drop.
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
#[repr(C)]
pub struct Drop {
    /// Relative to the camera, metres.
    pub place: [f32; 3],
    /// Which of [`Precipitation::kinds`] it is.
    pub kind: u32,
}

/// What the drops of one kind look like. A corner is at the drop, plus its end's place, plus or
/// minus `across`, plus its offset in the picture's plane.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct DropKind {
    /// From the drop to the middle of its lower and of its upper edge, metres in the world.
    pub ends: [Vec3; 2],
    /// Half its width, in the world.
    pub across: Vec3,
    /// Left, bottom, right and top, metres to the right and up as the camera sees it.
    pub flat: [f32; 4],
    /// Left, bottom, right and top of its part of the picture.
    pub uv: [f32; 4],
    /// At the bottom and the top.
    pub alpha: [f32; 2],
    /// Multiplies the light.
    pub colour: [f32; 3],
    pub light: DropLight,
}

/// How drops are lit and fade.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DropLight {
    /// The game's own rain and snow: by the ambient light and, as reflections are, by a part of
    /// the others. They fade out towards 40 m.
    #[default]
    Game,
    /// The SilverLining library's: by the ambient light and all of the sun or moon.
    Library,
}

/// The rain or snow of one frame.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Precipitation {
    /// At most [`MAX_KINDS`]; more are left out.
    pub kinds: Vec<DropKind>,
    pub drops: Vec<Drop>,
}

#[derive(Clone, Copy, Pod, Zeroable)]
#[repr(C)]
struct GpuKind {
    bottom: [f32; 3],
    alpha_bottom: f32,
    top: [f32; 3],
    alpha_top: f32,
    across: [f32; 3],
    library: f32,
    flat: [f32; 4],
    uv: [f32; 4],
    colour: [f32; 4],
}

impl From<&DropKind> for GpuKind {
    fn from(kind: &DropKind) -> Self {
        let [r, g, b] = kind.colour;
        Self {
            bottom: kind.ends[0].to_array(),
            alpha_bottom: kind.alpha[0],
            top: kind.ends[1].to_array(),
            alpha_top: kind.alpha[1],
            across: kind.across.to_array(),
            library: f32::from(u8::from(kind.light == DropLight::Library)),
            flat: kind.flat,
            uv: kind.uv,
            colour: [r, g, b, 0.0],
        }
    }
}

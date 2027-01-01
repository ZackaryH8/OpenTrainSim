//! Smoke and steam: squares that face the camera, blended over the finished picture.

use std::ops::Range;
use std::sync::Arc;

use bytemuck::{Pod, Zeroable};
use glam::Vec3;

pub(crate) use draw::SmokePipelines;

use crate::renderer::Uploader;
use crate::texture::GpuTexture;

mod draw;

/// One square.
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
#[repr(C)]
pub struct Puff {
    /// Relative to the camera, metres.
    pub place: Vec3,
    /// Half its side, metres.
    pub half: f32,
    /// Radians it is turned to the left.
    pub turn: f32,
    pub colour: [u8; 4],
    /// Left, top, right and bottom of its part of the picture.
    pub uv: [f32; 4],
}

/// How squares are lit and blended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum PuffLight {
    /// By the light there is as a whole.
    #[default]
    Even,
    /// By nothing. They are added to the picture, which they also hide.
    Glowing,
    /// As if each were a ball.
    Ball,
}

/// A picture that squares are parts of. Copies share it.
#[derive(Clone)]
pub struct PuffArt(Arc<wgpu::BindGroup>);

impl Uploader {
    pub fn puff_art(&self, picture: &GpuTexture) -> PuffArt {
        // The material's own values are not used.
        let unused = [0_u8; size_of::<crate::model::MaterialUniform>()];
        PuffArt(Arc::new(
            self.material_bind_group(&unused, self.with_white(picture)),
        ))
    }
}

/// Squares that are drawn alike, one after the other.
#[derive(Clone)]
pub struct PuffGroup {
    /// Which of [`Smoke::puffs`].
    pub puffs: Range<u32>,
    pub art: PuffArt,
    pub light: PuffLight,
    /// Four times as bright without deferred mode.
    pub intense: bool,
}

/// The smoke of one frame, in the order to draw it: the farthest first.
#[derive(Clone, Default)]
pub struct Smoke {
    pub puffs: Vec<Puff>,
    pub groups: Vec<PuffGroup>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_square_is_packed_for_the_shader() {
        assert_eq!(size_of::<Puff>(), 40);
    }
}

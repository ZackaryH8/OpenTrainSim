//! Putting things on the GPU, also from other threads.

use std::sync::Arc;

use assets::NamedShaders;
use wgpu::util::DeviceExt;

use crate::stages::MAX_TEXTURES;
use crate::texture::{self, GpuTexture};

/// Puts things on the GPU. Copies share everything, and can be used on other threads.
#[derive(Clone)]
pub struct Uploader {
    pub(super) device: wgpu::Device,
    pub(super) queue: wgpu::Queue,
    pub(super) material_layout: wgpu::BindGroupLayout,
    pub(crate) grey: GpuTexture,
    pub(crate) white: GpuTexture,
    pub(crate) flat_normal: GpuTexture,
    /// The game's named shaders, which older blended materials are drawn by.
    pub(super) named_shaders: Arc<NamedShaders>,
}

impl Uploader {
    pub fn device(&self) -> &wgpu::Device {
        &self.device
    }

    /// `None` if the GPU cannot take it.
    pub fn texture(&self, texture: &assets::Texture) -> Option<GpuTexture> {
        texture::upload(&self.device, &self.queue, texture)
    }

    pub(crate) fn named_shaders(&self) -> &NamedShaders {
        &self.named_shaders
    }

    /// `textures` are the material's in order; the first may be one frame of several.
    pub(crate) fn material_bind_group(
        &self,
        uniform: &[u8],
        textures: [&GpuTexture; MAX_TEXTURES],
    ) -> wgpu::BindGroup {
        let uniform = self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("material"),
                contents: uniform,
                usage: wgpu::BufferUsages::UNIFORM,
            });
        let mut entries = vec![wgpu::BindGroupEntry {
            binding: 0,
            resource: uniform.as_entire_binding(),
        }];
        entries.extend(
            (1..)
                .zip(textures)
                .map(|(binding, texture)| wgpu::BindGroupEntry {
                    binding,
                    resource: wgpu::BindingResource::TextureView(&texture.0),
                }),
        );
        self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("material"),
            layout: &self.material_layout,
            entries: &entries,
        })
    }
}

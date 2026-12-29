//! Putting things on the GPU, also from other threads.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError, Weak};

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
    /// The textures of files that something still uses, so that each is on the GPU once.
    pub(super) files: Arc<Mutex<HashMap<PathBuf, Weak<wgpu::TextureView>>>>,
}

impl Uploader {
    pub fn device(&self) -> &wgpu::Device {
        &self.device
    }

    /// `None` if the GPU cannot take it.
    pub fn texture(&self, texture: &assets::Texture) -> Option<GpuTexture> {
        texture::upload(&self.device, &self.queue, texture)
    }

    /// The texture of a file: the one already on the GPU if anything still uses it, or else what
    /// `load` makes of the file.
    pub fn file_texture<E>(
        &self,
        path: &Path,
        load: impl FnOnce() -> Result<GpuTexture, E>,
    ) -> Result<GpuTexture, E> {
        let files = || self.files.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(view) = files().get(path).and_then(Weak::upgrade) {
            return Ok(GpuTexture(view));
        }
        // Not locked while loading, so other threads can go on.
        let texture = load()?;
        files().insert(path.to_owned(), Arc::downgrade(&texture.0));
        Ok(texture)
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

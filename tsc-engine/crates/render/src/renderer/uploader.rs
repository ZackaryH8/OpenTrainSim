//! Putting things on the GPU, also from other threads.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::pin::pin;
use std::sync::atomic::{AtomicI32, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::task::{Context, Poll, Waker};

use assets::NamedShaders;

use super::pipelines::ModelPipelines;
use crate::model::{MATERIAL_BYTES, NOTHING};
use crate::stages::MAX_TEXTURES;
use crate::texture::{self, GpuTexture};

/// Puts things on the GPU. Copies share everything, and can be used on other threads.
#[derive(Clone)]
pub struct Uploader {
    pub(super) device: wgpu::Device,
    pub(crate) queue: wgpu::Queue,
    pub(super) material_layout: wgpu::BindGroupLayout,
    pub(crate) pipelines: Arc<ModelPipelines>,
    pub(crate) grey: GpuTexture,
    pub(crate) white: GpuTexture,
    pub(crate) flat_normal: GpuTexture,
    /// How the water tilts on each pane, and last what glass shows that is no pane.
    pub(crate) water_maps: [GpuTexture; crate::windscreen::MAPS],
    /// The game's named shaders, which older blended materials are drawn by.
    pub(super) named_shaders: Arc<NamedShaders>,
    /// Zeros, for what a draw does not use of a vertex.
    pub(crate) nothing: wgpu::Buffer,
    /// Settings of a material there was no room for.
    plain: wgpu::Buffer,
    room: Arc<Room>,
    /// The textures of files that something still uses, so that each is on the GPU once.
    pub(super) files: Arc<Mutex<HashMap<PathBuf, Weak<wgpu::TextureView>>>>,
    /// Whose textures are wanted: 0 spring, 1 summer, 2 autumn, 3 winter.
    season: Arc<AtomicI32>,
}

/// How much may go on the GPU, for all copies of an [`Uploader`].
struct Room {
    /// How many things did not fit.
    refusals: AtomicU32,
    /// The most pixels along a side of a texture, as the player has it.
    largest: AtomicU32,
    /// The same, for lack of room.
    squeezed: AtomicU32,
    /// Bytes put on the GPU since they were last sent off.
    waiting: AtomicU64,
}

/// Goes on after what does not fit the GPU, and after what then cannot be drawn. Other errors are
/// mistakes in the program and end it, as they do without this.
fn watch(device: &wgpu::Device, room: &Arc<Room>) {
    /// Errors told of at most.
    const TOLD: u32 = 20;
    let room = room.clone();
    let told = AtomicU32::new(0);
    device.on_uncaptured_error(Arc::new(move |error: wgpu::Error| {
        if matches!(error, wgpu::Error::OutOfMemory { .. }) {
            room.refusals.fetch_add(1, Ordering::Relaxed);
        } else if room.refusals.load(Ordering::Relaxed) == 0 {
            panic!("GPU error: {error}");
        }
        if told.fetch_add(1, Ordering::Relaxed) < TOLD {
            eprintln!("GPU error: {error}");
        }
    }));
}

impl Uploader {
    pub(super) fn new(
        device: wgpu::Device,
        queue: wgpu::Queue,
        material_layout: wgpu::BindGroupLayout,
        pipelines: ModelPipelines,
    ) -> Self {
        let zeros = |label, size, usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size,
                usage,
                mapped_at_creation: false,
            })
        };
        let room = Arc::new(Room {
            refusals: AtomicU32::new(0),
            largest: AtomicU32::new(u32::MAX),
            squeezed: AtomicU32::new(u32::MAX),
            waiting: AtomicU64::new(0),
        });
        watch(&device, &room);
        let either = wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::INDEX;
        Self {
            grey: texture::solid(&device, &queue, [128, 128, 128, 255]),
            white: texture::solid(&device, &queue, [255; 4]),
            flat_normal: texture::solid(&device, &queue, [128, 128, 255, 255]),
            water_maps: crate::windscreen::maps(&device),
            nothing: zeros("nothing", NOTHING.len() as u64, either),
            plain: zeros("material", MATERIAL_BYTES, wgpu::BufferUsages::UNIFORM),
            material_layout,
            pipelines: Arc::new(pipelines),
            named_shaders: Arc::default(),
            room,
            files: Arc::default(),
            season: Arc::new(AtomicI32::new(1)),
            device,
            queue,
        }
    }

    /// Textures put on the GPU from now on have at most this many pixels along a side, if they
    /// have smaller versions of themselves.
    pub fn set_largest_texture(&self, pixels: u32) {
        self.room.largest.store(pixels, Ordering::Relaxed);
    }

    /// The same for lack of room, on top of [`set_largest_texture`](Self::set_largest_texture).
    pub fn squeeze_textures(&self, pixels: u32) {
        self.room.squeezed.store(pixels, Ordering::Relaxed);
    }

    /// What [`set_largest_texture`](Self::set_largest_texture) was last given.
    pub(crate) fn largest_texture(&self) -> u32 {
        self.room.largest.load(Ordering::Relaxed)
    }

    /// How many things have been left out for lack of memory so far.
    pub fn refusals(&self) -> u32 {
        self.room.refusals.load(Ordering::Relaxed)
    }

    /// What `make` puts on the GPU, or `None` if there is no memory for it.
    fn with_room<T>(&self, make: impl FnOnce() -> Option<T>) -> Option<T> {
        let scope = self.device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        let made = make();
        // Errors are known at once except in a browser.
        let error = pin!(scope.pop()).poll(&mut Context::from_waker(Waker::noop()));
        if let Poll::Ready(None) = error {
            return made;
        }
        self.room.refusals.fetch_add(1, Ordering::Relaxed);
        None
    }

    /// Sends off what waits to be copied to the GPU if it is a lot. Until then there is a second
    /// copy of it all, and the next frame has to wait for everything at once.
    fn send(&self, bytes: usize) {
        const MOST: u64 = 8 << 20;
        let bytes = bytes as u64;
        if self.room.waiting.fetch_add(bytes, Ordering::Relaxed) + bytes < MOST {
            return;
        }
        self.room.waiting.store(0, Ordering::Relaxed);
        self.queue.submit([]);
        // Frees what has been copied. A lost GPU shows when the next frame is drawn.
        self.device.poll(wgpu::PollType::Poll).ok();
    }

    /// A buffer that everything drawn needs. If there is no memory for it, what uses it is not
    /// drawn.
    pub(crate) fn fixed_buffer(
        &self,
        label: &str,
        contents: &[u8],
        usage: wgpu::BufferUsages,
    ) -> wgpu::Buffer {
        let buffer = self.empty_buffer(label, contents.len(), usage);
        self.fill(&buffer, contents);
        buffer
    }

    /// A buffer that holds `contents`, which are not empty. `None` if there is no memory for it.
    pub(crate) fn buffer(
        &self,
        label: &str,
        contents: &[u8],
        usage: wgpu::BufferUsages,
    ) -> Option<wgpu::Buffer> {
        self.send(contents.len());
        let buffer = self.with_room(|| Some(self.empty_buffer(label, contents.len(), usage)))?;
        self.fill(&buffer, contents);
        Some(buffer)
    }

    fn empty_buffer(&self, label: &str, bytes: usize, usage: wgpu::BufferUsages) -> wgpu::Buffer {
        self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size: (bytes as u64).next_multiple_of(wgpu::COPY_BUFFER_ALIGNMENT),
            usage: usage | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    /// Only whole units can be written, so the last one is filled up with zeros.
    fn fill(&self, buffer: &wgpu::Buffer, contents: &[u8]) {
        let whole = contents.len() - contents.len() % wgpu::COPY_BUFFER_ALIGNMENT as usize;
        let (whole, rest) = contents.split_at(whole);
        self.queue.write_buffer(buffer, 0, whole);
        if !rest.is_empty() {
            let mut last = [0; wgpu::COPY_BUFFER_ALIGNMENT as usize];
            last[..rest.len()].copy_from_slice(rest);
            self.queue.write_buffer(buffer, whole.len() as u64, &last);
        }
    }

    pub fn device(&self) -> &wgpu::Device {
        &self.device
    }

    /// As [`texture`](Self::texture), but never smaller than it is, for what is not a picture.
    pub fn whole_texture(&self, texture: &assets::Texture) -> Option<GpuTexture> {
        self.send(texture.mips.iter().map(|mip| mip.data.len()).sum());
        self.with_room(|| texture::upload(&self.device, &self.queue, texture, u32::MAX))
    }

    /// `None` if the GPU cannot take it.
    pub fn texture(&self, texture: &assets::Texture) -> Option<GpuTexture> {
        let squeezed = self.room.squeezed.load(Ordering::Relaxed);
        let largest = self.largest_texture().min(squeezed);
        self.send(texture.mips.iter().map(|mip| mip.data.len()).sum());
        self.with_room(|| texture::upload(&self.device, &self.queue, texture, largest))
    }

    /// The season whose textures whoever loads files should choose.
    pub fn season(&self) -> i32 {
        self.season.load(Ordering::Relaxed)
    }

    /// Sets it for all copies of this uploader. What is already loaded stays as it is.
    pub fn set_season(&self, season: i32) {
        self.season.store(season, Ordering::Relaxed);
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
            .buffer("material", uniform, wgpu::BufferUsages::UNIFORM)
            .unwrap_or_else(|| self.plain.clone());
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

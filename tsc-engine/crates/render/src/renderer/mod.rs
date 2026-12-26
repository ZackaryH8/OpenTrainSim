//! The renderer: the device, the frame's passes, and the light and air around everything.
//!
//! This file holds the `Renderer` and `render`. The children: `pipelines` builds the render pipelines,
//! `frame` plans a frame and makes its buffers and bind groups, and `post` is the antialiasing.

use std::collections::HashMap;
use std::sync::Arc;

use assets::{AlphaBlend, NamedShaders};
use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};
use wgpu::util::DeviceExt;

use crate::camera::{Camera, View};
use crate::ground::{Ground, GroundTile};
use crate::lamp::{self, Flare, GpuLamp, Lamp, MAX_LAMPS, QUAD_ATTRIBUTES, Quad};
use crate::model::{
    GpuDraw, GpuModel, GpuVertex, Look, Mark, NodePose, PipelineKey, Placement, Shape, Stage,
};
use crate::stages::MAX_TEXTURES;
use crate::texture::{self, GpuTexture};

mod flares;
mod frame;
mod pipelines;
mod post;
use flares::Flares;
use frame::*;
pub(crate) use pipelines::layout;
use pipelines::*;
pub use post::{Antialiasing, most_samples};
use post::{Post, Targets};

/// Features the device must be created with. The game's textures are block-compressed, and decals
/// need a mark beside the depth.
pub const REQUIRED_FEATURES: wgpu::Features =
    wgpu::Features::TEXTURE_COMPRESSION_BC.union(wgpu::Features::DEPTH32FLOAT_STENCIL8);

const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32FloatStencil8;

/// The mark of pixels whose surface is unlit; others have 0.
const UNLIT_MARK: u32 = 1;

/// A light that comes from one direction everywhere.
#[derive(Debug, Clone, Copy)]
pub struct Light {
    /// Towards where it comes from.
    pub towards: Vec3,
    pub colour: [f32; 3],
}

/// The light and air around everything.
#[derive(Debug, Clone, Copy)]
pub struct Environment {
    /// The sun or the moon.
    pub light: Light,
    pub ambient: [f32; 3],
    /// What shows where nothing is drawn.
    pub background: [f32; 3],
    pub fog_colour: [f32; 3],
    /// Of exponential fog, per metre; 0 for none.
    pub fog_density: f32,
    /// Whether it is night: models switch their `night` and `_day` parts with it.
    pub night: bool,
}

impl Default for Environment {
    /// A clear midday, for looking at models.
    fn default() -> Self {
        Self {
            light: Light {
                towards: Vec3::new(0.45, 0.7, 0.55),
                colour: [0.75, 0.72, 0.66],
            },
            ambient: [0.42, 0.44, 0.48],
            background: [0.62, 0.72, 0.82],
            fog_colour: [0.0; 3],
            fog_density: 0.0,
            night: false,
        }
    }
}

#[derive(Clone, Copy, Pod, Zeroable)]
#[repr(C)]
struct FrameUniform {
    view_projection: Mat4,
    sun_direction: [f32; 4],
    sun_colour: [f32; 4],
    ambient: [f32; 3],
    time: f32,
    camera_right: [f32; 4],
    camera_up: [f32; 4],
    fog_colour: [f32; 3],
    fog_density: f32,
    lamp_count: u32,
    pixel: f32,
    _padding: [u32; 2],
    lamps: [GpuLamp; MAX_LAMPS],
}

/// Copies of one model.
#[derive(Clone, Copy)]
pub struct Batch<'a> {
    pub model: &'a GpuModel,
    pub placements: &'a [Placement],
    /// Where the nodes of each copy are, in the order of `placements`. A shorter list, or a
    /// `None`, leaves the copy as the model has it.
    pub poses: &'a [Option<&'a NodePose>],
}

/// Everything in one frame.
#[derive(Clone, Copy, Default)]
pub struct Scene<'a> {
    pub batches: &'a [Batch<'a>],
    pub ground: Option<(&'a Ground, &'a [&'a GroundTile])>,
    /// Lights that shine from one place. The nearest few light the frame.
    pub lamps: &'a [Lamp],
    pub flares: &'a [Flare<'a>],
}

/// What a pipeline is made of, apart from what they all share.
pub(crate) struct Target<'a> {
    pub label: &'a str,
    pub shader: &'a str,
    pub vertex: &'a str,
    pub fragment: &'a str,
    /// For the groups after the frame's.
    pub layouts: &'a [&'a wgpu::BindGroupLayout],
    pub buffers: &'a [Option<wgpu::VertexBufferLayout<'a>>],
}

/// One copy of a draw, as the shader takes it.
#[derive(Clone, Copy, Pod, Zeroable)]
#[repr(C)]
struct Instance {
    /// From its node to the space around the camera.
    matrix: Mat4,
    /// Where in the lamp list its lamps begin, and how many there are.
    lamps: [u32; 2],
    _padding: [u32; 2],
}

/// One draw call.
struct Call<'a> {
    model: &'a GpuModel,
    draw: &'a GpuDraw,
    instances: std::ops::Range<u32>,
}

/// Puts things on the GPU. Copies share everything, and can be used on other threads.
#[derive(Clone)]
pub struct Uploader {
    device: wgpu::Device,
    queue: wgpu::Queue,
    material_layout: wgpu::BindGroupLayout,
    pub(crate) grey: GpuTexture,
    pub(crate) white: GpuTexture,
    pub(crate) flat_normal: GpuTexture,
    /// The game's named shaders, which older blended materials are drawn by.
    named_shaders: Arc<NamedShaders>,
}

pub struct Renderer {
    uploader: Uploader,
    format: wgpu::TextureFormat,
    shader: wgpu::ShaderModule,
    pipeline_layout: wgpu::PipelineLayout,
    frame_layout: wgpu::BindGroupLayout,
    pipelines: HashMap<PipelineKey, wgpu::RenderPipeline>,
    frame_uniform: wgpu::Buffer,
    frame_bind_group: wgpu::BindGroup,
    /// What shiny surfaces reflect.
    reflection: wgpu::TextureView,
    lamp_list: wgpu::Buffer,
    sampler: wgpu::Sampler,
    flares: Flares,
    environment: Environment,
    instances: wgpu::Buffer,
    antialiasing: Antialiasing,
    /// The most samples for each pixel the GPU can take.
    most_samples: u32,
    post: Post,
    targets: Option<Targets>,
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

impl Renderer {
    /// `format` is that of the views passed to [`render`](Self::render). It should not be an
    /// sRGB format, because colours are not converted. `most_samples` is from [`most_samples`].
    pub fn new(
        device: wgpu::Device,
        queue: wgpu::Queue,
        format: wgpu::TextureFormat,
        most_samples: u32,
    ) -> Self {
        let antialiasing = Antialiasing::of_level(Antialiasing::DEFAULT_LEVEL);
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("model"),
            source: wgpu::ShaderSource::Wgsl(
                concat!(include_str!("../frame.wgsl"), include_str!("../model.wgsl")).into(),
            ),
        });
        let uniform = wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        };
        let image = wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        };
        let sampler = wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering);
        let cube = wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::Cube,
            multisampled: false,
        };
        let list = wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only: true },
            has_dynamic_offset: false,
            min_binding_size: None,
        };
        let frame_layout = layout(&device, "frame", &[uniform, sampler, cube, list]);
        let material_layout = layout(&device, "material", &[uniform, image, image, image, image]);
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[Some(&frame_layout), Some(&material_layout)],
            immediate_size: 0,
        });

        let frame_uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("frame"),
            size: size_of::<FrameUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            anisotropy_clamp: 8,
            ..Default::default()
        });
        let post = Post::new(&device, format);
        let lamp_list = lamp_list_buffer(&device, 4096);
        let stand_in = texture::solid_cube(&device, &queue, [120, 140, 165, 255]);
        let frame_bind_group = frame_bind_group(
            &device,
            &frame_layout,
            &frame_uniform,
            &sampler,
            &stand_in,
            &lamp_list,
        );
        let flares = Flares::new(
            &device,
            format,
            &frame_layout,
            &material_layout,
            antialiasing.samples,
        );
        Self {
            flares,
            instances: instance_buffer(&device, 1024),
            uploader: Uploader {
                grey: texture::solid(&device, &queue, [128, 128, 128, 255]),
                white: texture::solid(&device, &queue, [255; 4]),
                flat_normal: texture::solid(&device, &queue, [128, 128, 255, 255]),
                material_layout,
                named_shaders: Arc::default(),
                device,
                queue,
            },
            format,
            shader,
            pipeline_layout,
            frame_layout,
            pipelines: HashMap::new(),
            frame_uniform,
            frame_bind_group,
            reflection: stand_in,
            lamp_list,
            sampler,
            environment: Environment::default(),
            antialiasing,
            most_samples,
            post,
            targets: None,
        }
    }

    pub fn device(&self) -> &wgpu::Device {
        &self.uploader.device
    }

    /// How edges are smoothed from now on. Samples the GPU cannot take become 4.
    pub fn set_antialiasing(&mut self, mut antialiasing: Antialiasing) {
        antialiasing.samples = antialiasing.samples.min(self.most_samples);
        if antialiasing == self.antialiasing {
            return;
        }
        let samples_differ = antialiasing.samples != self.antialiasing.samples;
        self.antialiasing = antialiasing;
        self.targets = None;
        // Pipelines only fit pictures with the samples they were made for.
        if samples_differ {
            let keys: Vec<_> = self.pipelines.drain().map(|(key, _)| key).collect();
            for key in keys {
                self.prepare_pipeline(key);
            }
            self.flares = Flares::new(
                &self.uploader.device,
                self.format,
                &self.frame_layout,
                &self.uploader.material_layout,
                antialiasing.samples,
            );
        }
    }

    /// Samples for each pixel of the scene.
    pub(crate) fn samples(&self) -> u32 {
        self.antialiasing.samples
    }

    /// The light and air of the frames from now on.
    pub fn set_environment(&mut self, environment: Environment) {
        self.environment = environment;
    }

    /// The picture that shiny surfaces reflect.
    pub fn set_reflection(&mut self, map: &assets::CubeMap) {
        self.reflection = texture::cube(self.device(), self.queue(), map);
        self.bind_frame();
    }

    fn bind_frame(&mut self) {
        self.frame_bind_group = frame_bind_group(
            self.device(),
            &self.frame_layout,
            &self.frame_uniform,
            &self.sampler,
            &self.reflection,
            &self.lamp_list,
        );
    }

    /// The format of the views that are drawn to.
    pub fn format(&self) -> wgpu::TextureFormat {
        self.format
    }

    pub fn queue(&self) -> &wgpu::Queue {
        &self.uploader.queue
    }

    /// For loading things on other threads.
    /// The game's named shaders, from [`NamedShaders::of_game`]. Models uploaded before this
    /// draw their older blended materials by name instead.
    pub fn set_named_shaders(&mut self, shaders: NamedShaders) {
        self.uploader.named_shaders = Arc::new(shaders);
    }

    pub fn uploader(&self) -> &Uploader {
        &self.uploader
    }

    /// Has to be called once for a model before it is drawn.
    pub fn prepare(&mut self, model: &GpuModel) {
        for draw in &model.draws {
            self.prepare_pipeline(draw.key);
        }
    }

    /// Draws one frame into `view`, which is `size` pixels wide and high.
    ///
    /// `time` drives animated materials. It is in seconds from any start, and should stop
    /// while the game is paused.
    pub fn render(
        &mut self,
        view: &wgpu::TextureView,
        size: (u32, u32),
        camera: &Camera,
        time: f64,
        scene: &Scene,
    ) {
        let seen = View::new(camera, size.0 as f32 / size.1 as f32);
        let limit = self.device().limits().max_texture_dimension_2d;
        let drawn = self.antialiasing.scene_size(size, limit);
        let surroundings = &self.environment;
        let (lamp_count, lamps) = lamp::choose(&seen, scene.lamps);
        let uniform = FrameUniform {
            view_projection: seen.matrix,
            sun_direction: surroundings
                .light
                .towards
                .normalize_or_zero()
                .extend(0.0)
                .to_array(),
            sun_colour: pad(surroundings.light.colour),
            ambient: surroundings.ambient,
            time: time as f32,
            camera_right: camera.right().extend(0.0).to_array(),
            camera_up: camera.up().extend(0.0).to_array(),
            fog_colour: surroundings.fog_colour,
            fog_density: surroundings.fog_density,
            lamp_count,
            pixel: seen.pixel(drawn),
            _padding: [0; 2],
            lamps,
        };
        let [r, g, b] = surroundings.background.map(f64::from);
        let background = wgpu::Color { r, g, b, a: 1.0 };
        self.queue()
            .write_buffer(&self.frame_uniform, 0, bytemuck::bytes_of(&uniform));

        let Plan {
            calls,
            solid,
            instances,
            lamp_list,
        } = plan(
            &seen,
            scene.batches,
            self.environment.night,
            &lamps[..lamp_count as usize],
        );
        if size_of_val(lamp_list.as_slice()) as u64 > self.lamp_list.size() {
            self.lamp_list = lamp_list_buffer(self.device(), lamp_list.len().next_power_of_two());
            self.bind_frame();
        }
        self.queue()
            .write_buffer(&self.lamp_list, 0, bytemuck::cast_slice(&lamp_list));
        let needed = size_of_val(instances.as_slice()) as u64;
        if needed > self.instances.size() {
            self.instances = instance_buffer(self.device(), instances.len().next_power_of_two());
        }
        self.queue()
            .write_buffer(&self.instances, 0, bytemuck::cast_slice(&instances));

        let flares = lamp::plan_flares(&seen, size.0 as f32 / size.1 as f32, scene.flares);
        self.flares
            .upload(&self.uploader.device, &self.uploader.queue, &flares.quads);

        if self
            .targets
            .as_ref()
            .is_none_or(|targets| targets.made_for != size)
        {
            let targets = self
                .post
                .targets(self.device(), self.format, self.antialiasing, size);
            self.targets = Some(targets);
        }
        let Some(targets) = &self.targets else {
            return;
        };
        let scene_view = targets.scene.as_ref().unwrap_or(view);
        let (colour, resolve_target, store) = match &targets.colour {
            Some(colour) => (colour, Some(scene_view), wgpu::StoreOp::Discard),
            None => (scene_view, None, wgpu::StoreOp::Store),
        };

        let mut encoder = self.device().create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: colour,
                    depth_slice: None,
                    resolve_target,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(background),
                        store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &targets.depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(0.0),
                        // The ghosts of lens flares read it afterwards.
                        store: if flares.ghosts.is_empty() {
                            wgpu::StoreOp::Discard
                        } else {
                            wgpu::StoreOp::Store
                        },
                    }),
                    stencil_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(0),
                        store: wgpu::StoreOp::Discard,
                    }),
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_bind_group(0, &self.frame_bind_group, &[]);
            pass.set_stencil_reference(UNLIT_MARK);
            // The ground costs the most for each pixel, so what hides it comes first. Decals lie
            // on it and come after.
            self.draw_calls(&mut pass, &calls[..solid], time);
            if let Some((ground, tiles)) = scene.ground {
                ground.draw(self, &mut pass, &seen, tiles.iter().copied());
            }
            self.draw_calls(&mut pass, &calls[solid..], time);
            // Glare is added over everything, so it comes last.
            self.flares.draw_glares(&mut pass, &flares);
        }
        self.flares.draw_ghosts(
            &self.uploader.device,
            &mut encoder,
            &self.frame_bind_group,
            scene_view,
            &targets.depth_read,
            &flares,
        );
        self.post.run(&mut encoder, targets, view);
        self.queue().submit([encoder.finish()]);
    }

    fn draw_calls(&self, pass: &mut wgpu::RenderPass, calls: &[Call], time: f64) {
        pass.set_vertex_buffer(1, self.instances.slice(..));
        for Call {
            model,
            draw,
            instances,
        } in calls
        {
            let (Some(pipeline), Some(material)) = (
                self.pipelines.get(&draw.key),
                &model.materials[draw.material],
            ) else {
                continue;
            };
            pass.set_pipeline(pipeline);
            pass.set_bind_group(1, material.at(time), &[]);
            pass.set_vertex_buffer(0, model.vertices.slice(..));
            pass.set_index_buffer(model.indices.slice(..), wgpu::IndexFormat::Uint32);
            let range = draw.first_index..draw.first_index + draw.index_count;
            pass.draw_indexed(range, draw.base_vertex, instances.clone());
        }
    }
}

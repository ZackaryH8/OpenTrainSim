use std::collections::HashMap;

use assets::AlphaBlend;
use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};
use wgpu::util::DeviceExt;

use crate::camera::{Camera, View};
use crate::ground::{Ground, GroundTile};
use crate::model::{
    GpuDraw, GpuModel, GpuVertex, Look, NodePose, PipelineKey, Placement, Shape, Stage,
};
use crate::texture::{self, GpuTexture};

/// Features the device must be created with. The game's textures are block-compressed.
pub const REQUIRED_FEATURES: wgpu::Features = wgpu::Features::TEXTURE_COMPRESSION_BC;

const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const SAMPLES: u32 = 4;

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
    sampler: wgpu::Sampler,
    environment: Environment,
    instances: wgpu::Buffer,
    /// Multisampled colour and depth, and the size they were made for.
    targets: Option<((u32, u32), wgpu::TextureView, wgpu::TextureView)>,
}

impl Uploader {
    pub fn device(&self) -> &wgpu::Device {
        &self.device
    }

    /// `None` if the GPU cannot take it.
    pub fn texture(&self, texture: &assets::Texture) -> Option<GpuTexture> {
        texture::upload(&self.device, &self.queue, texture)
    }

    pub(crate) fn material_bind_group(
        &self,
        uniform: &[u8],
        first: &GpuTexture,
        second: &GpuTexture,
    ) -> wgpu::BindGroup {
        let uniform = self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("material"),
                contents: uniform,
                usage: wgpu::BufferUsages::UNIFORM,
            });
        self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("material"),
            layout: &self.material_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&first.0),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&second.0),
                },
            ],
        })
    }
}

impl Renderer {
    /// `format` is that of the views passed to [`render`](Self::render). It should not be an
    /// sRGB format, because colours are not converted.
    pub fn new(device: wgpu::Device, queue: wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("model"),
            source: wgpu::ShaderSource::Wgsl(
                concat!(include_str!("frame.wgsl"), include_str!("model.wgsl")).into(),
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
        let frame_layout = layout(&device, "frame", &[uniform, sampler, cube]);
        let material_layout = layout(&device, "material", &[uniform, image, image]);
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
        let stand_in = texture::solid_cube(&device, &queue, [120, 140, 165, 255]);
        let frame_bind_group =
            frame_bind_group(&device, &frame_layout, &frame_uniform, &sampler, &stand_in);
        Self {
            instances: instance_buffer(&device, 1024),
            uploader: Uploader {
                grey: texture::solid(&device, &queue, [128, 128, 128, 255]),
                white: texture::solid(&device, &queue, [255; 4]),
                flat_normal: texture::solid(&device, &queue, [128, 128, 255, 255]),
                material_layout,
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
            sampler,
            environment: Environment::default(),
            targets: None,
        }
    }

    pub fn device(&self) -> &wgpu::Device {
        &self.uploader.device
    }

    /// The light and air of the frames from now on.
    pub fn set_environment(&mut self, environment: Environment) {
        self.environment = environment;
    }

    /// The picture that shiny surfaces reflect.
    pub fn set_reflection(&mut self, map: &assets::CubeMap) {
        let cube = texture::cube(self.device(), self.queue(), map);
        self.frame_bind_group = frame_bind_group(
            self.device(),
            &self.frame_layout,
            &self.frame_uniform,
            &self.sampler,
            &cube,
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
    pub fn uploader(&self) -> &Uploader {
        &self.uploader
    }

    /// Has to be called once for a model before it is drawn.
    pub fn prepare(&mut self, model: &GpuModel) {
        for draw in &model.draws {
            self.prepare_pipeline(draw.key);
        }
    }

    /// Makes a pipeline for a solid surface.
    pub(crate) fn create_pipeline(&self, target: &Target) -> wgpu::RenderPipeline {
        let shader = self
            .device()
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some(target.label),
                source: wgpu::ShaderSource::Wgsl(target.shader.into()),
            });
        let mut layouts = vec![Some(&self.frame_layout)];
        layouts.extend(target.layouts.iter().copied().map(Some));
        let layout = self
            .device()
            .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(target.label),
                bind_group_layouts: &layouts,
                immediate_size: 0,
            });
        self.device()
            .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(target.label),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(target.vertex),
                    compilation_options: Default::default(),
                    buffers: target.buffers,
                },
                primitive: wgpu::PrimitiveState {
                    cull_mode: Some(wgpu::Face::Back),
                    ..Default::default()
                },
                depth_stencil: Some(depth_state(true)),
                multisample: multisample_state(),
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(target.fragment),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: self.format,
                        blend: None,
                        write_mask: wgpu::ColorWrites::COLOR,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
    }

    /// Makes the pipeline for `key` if there is none yet.
    fn prepare_pipeline(&mut self, key: PipelineKey) {
        if !self.pipelines.contains_key(&key) {
            let pipeline = self.create_model_pipeline(key);
            self.pipelines.insert(key, pipeline);
        }
    }

    fn create_model_pipeline(&self, key: PipelineKey) -> wgpu::RenderPipeline {
        let instance_attributes = wgpu::vertex_attr_array![
            6 => Float32x4, 7 => Float32x4, 8 => Float32x4, 9 => Float32x4
        ];
        self.device()
            .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(&format!("{key:?}")),
                layout: Some(&self.pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &self.shader,
                    entry_point: Some(match key.shape {
                        Shape::Mesh => "vertex_mesh",
                        Shape::Plant => "vertex_plant",
                        Shape::FacingCamera => "vertex_facing_camera",
                        Shape::AroundAxis => "vertex_around_axis",
                    }),
                    compilation_options: Default::default(),
                    buffers: &[
                        Some(wgpu::VertexBufferLayout {
                            array_stride: size_of::<GpuVertex>() as u64,
                            step_mode: wgpu::VertexStepMode::Vertex,
                            attributes: &GpuVertex::ATTRIBUTES,
                        }),
                        Some(wgpu::VertexBufferLayout {
                            array_stride: size_of::<Mat4>() as u64,
                            step_mode: wgpu::VertexStepMode::Instance,
                            attributes: &instance_attributes,
                        }),
                    ],
                },
                primitive: wgpu::PrimitiveState {
                    front_face: wgpu::FrontFace::Ccw,
                    cull_mode: (!key.two_sided).then_some(wgpu::Face::Back),
                    ..Default::default()
                },
                depth_stencil: Some(depth_state(key.depth_write)),
                multisample: multisample_state(),
                fragment: Some(wgpu::FragmentState {
                    module: &self.shader,
                    entry_point: Some(match key.look {
                        Look::Lit => "fragment_lit",
                        Look::Unlit => "fragment_unlit",
                        Look::LightMapped => "fragment_light_mapped",
                        Look::Glossy => "fragment_glossy",
                        Look::Bumped => "fragment_bumped",
                        Look::Glass => "fragment_glass",
                    }),
                    compilation_options: wgpu::PipelineCompilationOptions {
                        // What is added to or taken from the picture fades out instead of
                        // turning the colour of the fog.
                        constants: match key.blend {
                            AlphaBlend::Add | AlphaBlend::Subtract => &[("FOG_TO_BLACK", 1.0)],
                            AlphaBlend::None | AlphaBlend::Blend => &[],
                        },
                        ..Default::default()
                    },
                    targets: &[Some(wgpu::ColorTargetState {
                        format: self.format,
                        blend: blend_state(key.blend),
                        write_mask: wgpu::ColorWrites::COLOR,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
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
        let surroundings = &self.environment;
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
        };
        let [r, g, b] = surroundings.background.map(f64::from);
        let background = wgpu::Color { r, g, b, a: 1.0 };
        self.queue()
            .write_buffer(&self.frame_uniform, 0, bytemuck::bytes_of(&uniform));

        let (calls, matrices) = plan(&seen, scene.batches);
        let needed = size_of_val(matrices.as_slice()) as u64;
        if needed > self.instances.size() {
            self.instances = instance_buffer(self.device(), matrices.len().next_power_of_two());
        }
        self.queue()
            .write_buffer(&self.instances, 0, bytemuck::cast_slice(&matrices));

        if self
            .targets
            .as_ref()
            .is_none_or(|(made_for, ..)| *made_for != size)
        {
            let target = |format| multisampled_target(self.device(), size, format);
            self.targets = Some((size, target(self.format), target(DEPTH_FORMAT)));
        }
        let Some((_, colour, depth)) = &self.targets else {
            return;
        };

        let mut encoder = self.device().create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: colour,
                    depth_slice: None,
                    resolve_target: Some(view),
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(background),
                        store: wgpu::StoreOp::Discard,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(0.0),
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_bind_group(0, &self.frame_bind_group, &[]);
            // Decals lie on the ground, so it comes first.
            if let Some((ground, tiles)) = scene.ground {
                ground.draw(self.queue(), &mut pass, &seen, tiles.iter().copied());
            }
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
                pass.draw_indexed(range, draw.base_vertex, instances);
            }
        }
        self.queue().submit([encoder.finish()]);
    }
}

/// Decides what to draw and in which order, with one matrix for each instance.
fn plan<'a>(view: &View, batches: &[Batch<'a>]) -> (Vec<Call<'a>>, Vec<Mat4>) {
    let (mut calls, mut matrices) = (Vec::new(), Vec::new());
    type Copy<'a> = (Mat4, Option<&'a NodePose>);
    let mut near: Vec<(&GpuModel, Vec<Copy<'a>>)> = batches
        .iter()
        .map(|batch| {
            let copies = batch.placements.iter().enumerate();
            let copies = copies.filter_map(|(index, placement)| {
                let pose = batch.poses.get(index).copied().flatten();
                Some((batch.model.place(placement, view)?, pose))
            });
            (batch.model, copies.collect())
        })
        .collect();
    near.retain(|(_, places)| !places.is_empty());

    // Copies of a model share a draw call, except where they have to be sorted.
    for stage in [Stage::Solid, Stage::Decal] {
        for (model, places) in &near {
            for draw in model.draws.iter().filter(|draw| draw.stage == stage) {
                let first = matrices.len() as u32;
                matrices.extend(
                    places
                        .iter()
                        .filter(|(place, pose)| model.shows(draw, place, *pose))
                        .map(|(place, pose)| place * model.node_matrix(draw.node, *pose)),
                );
                let instances = first..matrices.len() as u32;
                if !instances.is_empty() {
                    calls.push(Call {
                        model,
                        draw,
                        instances,
                    });
                }
            }
        }
    }

    let mut sorted = Vec::new();
    for (model, places) in &near {
        for draw in model
            .draws
            .iter()
            .filter(|draw| draw.stage == Stage::Sorted)
        {
            for (place, pose) in places
                .iter()
                .filter(|(place, pose)| model.shows(draw, place, *pose))
            {
                sorted.push((
                    model.sort_distance(draw, place),
                    *model,
                    draw,
                    *place,
                    *pose,
                ));
            }
        }
    }
    // Stable, so that draws at the same distance keep the model's order.
    sorted.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (_, model, draw, place, pose) in sorted {
        let index = matrices.len() as u32;
        matrices.push(place * model.node_matrix(draw.node, pose));
        calls.push(Call {
            model,
            draw,
            instances: index..index + 1,
        });
    }
    (calls, matrices)
}

fn frame_bind_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    uniform: &wgpu::Buffer,
    sampler: &wgpu::Sampler,
    reflection: &wgpu::TextureView,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("frame"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::TextureView(reflection),
            },
        ],
    })
}

fn pad([x, y, z]: [f32; 3]) -> [f32; 4] {
    [x, y, z, 0.0]
}

fn blend_state(blend: AlphaBlend) -> Option<wgpu::BlendState> {
    use wgpu::{BlendFactor, BlendOperation};
    let (src_factor, dst_factor, operation) = match blend {
        AlphaBlend::None => return None,
        AlphaBlend::Blend => (
            BlendFactor::SrcAlpha,
            BlendFactor::OneMinusSrcAlpha,
            BlendOperation::Add,
        ),
        AlphaBlend::Add => (BlendFactor::SrcAlpha, BlendFactor::One, BlendOperation::Add),
        AlphaBlend::Subtract => (
            BlendFactor::SrcAlpha,
            BlendFactor::One,
            BlendOperation::ReverseSubtract,
        ),
    };
    let component = wgpu::BlendComponent {
        src_factor,
        dst_factor,
        operation,
    };
    Some(wgpu::BlendState {
        color: component,
        alpha: component,
    })
}

fn depth_state(write: bool) -> wgpu::DepthStencilState {
    wgpu::DepthStencilState {
        format: DEPTH_FORMAT,
        depth_write_enabled: Some(write),
        depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
        stencil: Default::default(),
        bias: Default::default(),
    }
}

fn multisample_state() -> wgpu::MultisampleState {
    wgpu::MultisampleState {
        count: SAMPLES,
        ..Default::default()
    }
}

pub(crate) fn layout(
    device: &wgpu::Device,
    label: &str,
    bindings: &[wgpu::BindingType],
) -> wgpu::BindGroupLayout {
    let entries: Vec<_> = (0..)
        .zip(bindings)
        .map(|(binding, &ty)| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty,
            count: None,
        })
        .collect();
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some(label),
        entries: &entries,
    })
}

fn instance_buffer(device: &wgpu::Device, matrices: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("instances"),
        size: (matrices * size_of::<Mat4>()) as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn multisampled_target(
    device: &wgpu::Device,
    (width, height): (u32, u32),
    format: wgpu::TextureFormat,
) -> wgpu::TextureView {
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("multisampled target"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: SAMPLES,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
            texture_binding_view_dimension: None,
        })
        .create_view(&Default::default())
}

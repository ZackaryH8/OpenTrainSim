//! Antialiasing: the game's levels, the pictures a frame is drawn to, and the passes after it.

use super::*;

/// How edges are smoothed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Antialiasing {
    /// Samples for each pixel: 1, 4 or 8.
    pub samples: u32,
    /// How many times wider and higher the scene is drawn than it is shown.
    pub scale: [u32; 2],
    /// Whether edges in the finished picture are softened.
    pub fxaa: bool,
}

impl Antialiasing {
    /// The levels of the game's setting, in its order. Its menu leaves out the last two.
    pub const LEVELS: [(&'static str, Self); 12] = [
        ("Off", Self::level(1, [1, 1], false)),
        ("FXAA", Self::level(1, [1, 1], true)),
        ("FXAA + 4 x MSAA", Self::level(4, [1, 1], true)),
        ("FXAA + 8 x MSAA", Self::level(8, [1, 1], true)),
        ("FXAA + 1 x 2 SSAA", Self::level(1, [1, 2], true)),
        ("FXAA + 2 x 1 SSAA", Self::level(1, [2, 1], true)),
        ("FXAA + 2 x 2 SSAA", Self::level(1, [2, 2], true)),
        ("FXAA + 2 x 3 SSAA", Self::level(1, [2, 3], true)),
        ("FXAA + 3 x 2 SSAA", Self::level(1, [3, 2], true)),
        ("FXAA + 3 x 3 SSAA", Self::level(1, [3, 3], true)),
        ("FXAA + 2 x 4 SSAA", Self::level(1, [2, 4], true)),
        ("FXAA + 4 x 2 SSAA", Self::level(1, [4, 2], true)),
    ];
    /// The level to start with: FXAA and 4 samples.
    pub const DEFAULT_LEVEL: usize = 2;

    const fn level(samples: u32, scale: [u32; 2], fxaa: bool) -> Self {
        Self {
            samples,
            scale,
            fxaa,
        }
    }

    /// The level with this number, or the last one.
    pub fn of_level(level: usize) -> Self {
        Self::LEVELS[level.min(Self::LEVELS.len() - 1)].1
    }

    /// How large to draw a scene shown at `size`, with textures at most `limit` wide and high.
    pub(super) fn scene_size(self, size: (u32, u32), limit: u32) -> (u32, u32) {
        let fit = |shown: u32, scale: u32| {
            (1..=scale)
                .rev()
                .filter_map(|scale| shown.checked_mul(scale))
                .find(|&drawn| drawn <= limit)
                .unwrap_or(shown)
        };
        (fit(size.0, self.scale[0]), fit(size.1, self.scale[1]))
    }
}

/// The most samples for each pixel, up to 8, that pictures of `format` can have. For more than 4
/// the device needs [`wgpu::Features::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES`].
pub fn most_samples(
    adapter: &wgpu::Adapter,
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
) -> u32 {
    let eight = device
        .features()
        .contains(wgpu::Features::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES)
        && [format, DEPTH_FORMAT].into_iter().all(|format| {
            let features = adapter.get_texture_format_features(format);
            features.flags.sample_count_supported(8)
        });
    if eight { 8 } else { 4 }
}

/// The pipelines of the passes after the scene.
pub(super) struct Post {
    layout: wgpu::BindGroupLayout,
    nearest: wgpu::Sampler,
    smooth: wgpu::Sampler,
    shrink: wgpu::RenderPipeline,
    fxaa: wgpu::RenderPipeline,
}

/// The pictures of a frame, and the size they were made for.
pub(super) struct Targets {
    pub made_for: (u32, u32),
    pub colour: Option<wgpu::TextureView>,
    pub depth: wgpu::TextureView,
    /// The depths alone, for shaders to read.
    pub depth_read: wgpu::TextureView,
    /// The scene with one sample for each pixel, if passes follow.
    pub scene: Option<wgpu::TextureView>,
    passes: Vec<Pass>,
}

struct Pass {
    fxaa: bool,
    from: wgpu::BindGroup,
    /// `None` for the screen.
    to: Option<wgpu::TextureView>,
}

impl Post {
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let sampler = |filter| {
            device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("post"),
                mag_filter: filter,
                min_filter: filter,
                ..Default::default()
            })
        };
        let filtering = wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering);
        let picture = wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        };
        let layout = layout(device, "post", &[picture, filtering, filtering]);
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("post"),
            source: wgpu::ShaderSource::Wgsl(include_str!("../post.wgsl").into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("post"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = |fragment| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(fragment),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vertex_screen"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(fragment),
                    compilation_options: Default::default(),
                    targets: &[Some(format.into())],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        Self {
            nearest: sampler(wgpu::FilterMode::Nearest),
            smooth: sampler(wgpu::FilterMode::Linear),
            shrink: pipeline("fragment_shrink"),
            fxaa: pipeline("fragment_fxaa"),
            layout,
        }
    }

    /// Makes the pictures for frames shown at `size`.
    pub fn targets(
        &self,
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        antialiasing: Antialiasing,
        size: (u32, u32),
    ) -> Targets {
        let drawn = antialiasing.scene_size(size, device.limits().max_texture_dimension_2d);
        let shrink = drawn != size;
        let single = |size| picture(device, size, format, 1);
        let mut passes = Vec::new();
        let mut from = (shrink || antialiasing.fxaa).then(|| single(drawn));
        let scene = from.clone();
        for (wanted, fxaa) in [(shrink, false), (antialiasing.fxaa, true)] {
            let Some(source) = from.as_ref().filter(|_| wanted) else {
                continue;
            };
            let to = (!fxaa && antialiasing.fxaa).then(|| single(size));
            passes.push(Pass {
                fxaa,
                from: self.bind(device, source),
                to: to.clone(),
            });
            from = to;
        }
        let samples = antialiasing.samples;
        let depth = picture(device, drawn, DEPTH_FORMAT, samples);
        let depth_read = depth.texture().create_view(&wgpu::TextureViewDescriptor {
            aspect: wgpu::TextureAspect::DepthOnly,
            ..Default::default()
        });
        Targets {
            made_for: size,
            colour: (samples > 1).then(|| picture(device, drawn, format, samples)),
            depth,
            depth_read,
            scene,
            passes,
        }
    }

    fn bind(&self, device: &wgpu::Device, picture: &wgpu::TextureView) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("post"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(picture),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.nearest),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&self.smooth),
                },
            ],
        })
    }

    /// Turns the drawn scene into what is shown in `screen`.
    pub fn run(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        targets: &Targets,
        screen: &wgpu::TextureView,
    ) {
        for step in &targets.passes {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("post"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: step.to.as_ref().unwrap_or(screen),
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(if step.fxaa { &self.fxaa } else { &self.shrink });
            pass.set_bind_group(0, &step.from, &[]);
            pass.draw(0..3, 0..1);
        }
    }
}

/// A picture to draw to. With one sample, or of depths, it can also be read.
pub(crate) fn picture(
    device: &wgpu::Device,
    (width, height): (u32, u32),
    format: wgpu::TextureFormat,
    samples: u32,
) -> wgpu::TextureView {
    let mut usage = wgpu::TextureUsages::RENDER_ATTACHMENT;
    if samples == 1 || format == DEPTH_FORMAT {
        usage |= wgpu::TextureUsages::TEXTURE_BINDING;
    }
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("frame picture"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: samples,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage,
            view_formats: &[],
            texture_binding_view_dimension: None,
        })
        .create_view(&Default::default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_are_the_games() {
        let of = |level| {
            let Antialiasing {
                samples,
                scale,
                fxaa,
            } = Antialiasing::of_level(level);
            (samples, scale, fxaa)
        };
        assert_eq!(of(0), (1, [1, 1], false));
        assert_eq!(of(1), (1, [1, 1], true));
        assert_eq!(of(3), (8, [1, 1], true));
        assert_eq!(of(4), (1, [1, 2], true));
        assert_eq!(of(11), (1, [4, 2], true));
        assert_eq!(of(99), of(11));
    }

    #[test]
    fn a_scene_too_large_for_the_gpu_is_drawn_smaller() {
        let size = |level, limit| Antialiasing::of_level(level).scene_size((1920, 1080), limit);
        assert_eq!(size(2, 8192), (1920, 1080));
        assert_eq!(size(7, 8192), (3840, 3240));
        assert_eq!(size(11, 4096), (3840, 2160));
        assert_eq!(size(9, 2048), (1920, 1080));
    }

    #[test]
    fn the_shader_is_valid() {
        let module = wgpu::naga::front::wgsl::parse_str(include_str!("../post.wgsl")).unwrap();
        let mut validator = wgpu::naga::valid::Validator::new(
            wgpu::naga::valid::ValidationFlags::all(),
            wgpu::naga::valid::Capabilities::empty(),
        );
        validator.validate(&module).unwrap();
    }
}

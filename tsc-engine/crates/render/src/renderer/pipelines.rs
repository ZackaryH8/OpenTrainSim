//! Building the render pipelines for models, ground and flares, and the states they share.

use super::*;

impl Renderer {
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
                // Drawn after the models, but what lies exactly in it still shows.
                depth_stencil: Some(wgpu::DepthStencilState {
                    depth_compare: Some(wgpu::CompareFunction::Greater),
                    ..depth_state(true, Mark::SetLit)
                }),
                multisample: multisample_state(self.samples()),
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
    pub(super) fn prepare_pipeline(&mut self, key: PipelineKey) {
        if !self.pipelines.contains_key(&key) {
            let pipeline = self.create_model_pipeline(key);
            self.pipelines.insert(key, pipeline);
        }
    }

    pub(super) fn create_model_pipeline(&self, key: PipelineKey) -> wgpu::RenderPipeline {
        let added = matches!(key.blend, AlphaBlend::Add | AlphaBlend::Subtract);
        // Which samples of a pixel a cut-out surface fills goes by its alpha.
        let soft = key.cut_out && key.blend == AlphaBlend::None && self.samples() > 1;
        let instance_attributes = wgpu::vertex_attr_array![
            6 => Float32x4, 7 => Float32x4, 8 => Float32x4, 9 => Float32x4, 10 => Uint32x2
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
                        Shape::Wire => "vertex_wire",
                    }),
                    compilation_options: Default::default(),
                    buffers: &[
                        Some(wgpu::VertexBufferLayout {
                            array_stride: size_of::<GpuVertex>() as u64,
                            step_mode: wgpu::VertexStepMode::Vertex,
                            attributes: &GpuVertex::ATTRIBUTES,
                        }),
                        Some(wgpu::VertexBufferLayout {
                            array_stride: size_of::<Instance>() as u64,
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
                depth_stencil: Some(depth_state(key.depth_write, key.mark)),
                multisample: wgpu::MultisampleState {
                    alpha_to_coverage_enabled: soft,
                    ..multisample_state(self.samples())
                },
                fragment: Some(wgpu::FragmentState {
                    module: &self.shader,
                    entry_point: Some(match key.look {
                        Look::Lit => "fragment_lit",
                        Look::Unlit => "fragment_unlit",
                        Look::UnlitDecal => "fragment_unlit_decal",
                        Look::LightMapped => "fragment_light_mapped",
                        Look::Glossy => "fragment_glossy",
                        Look::Bumped => "fragment_bumped",
                        Look::Glass => "fragment_glass",
                        Look::Wire => "fragment_wire",
                    }),
                    compilation_options: wgpu::PipelineCompilationOptions {
                        // What is added to or taken from the picture fades out instead of
                        // turning the colour of the fog.
                        constants: &[
                            ("FOG_TO_BLACK", f64::from(u8::from(added))),
                            ("CUT_OUT", f64::from(u8::from(key.cut_out))),
                            ("SOFT", f64::from(u8::from(soft))),
                        ],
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
}

pub(super) fn blend_state(blend: AlphaBlend) -> Option<wgpu::BlendState> {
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

/// Where the mark for unlit surfaces is `UNLIT_MARK`, the surface is one.
fn stencil_state(mark: Mark) -> wgpu::StencilState {
    use wgpu::{CompareFunction, StencilOperation};
    let (compare, pass_op) = match mark {
        Mark::Ignore => return Default::default(),
        Mark::SetLit => (CompareFunction::Always, StencilOperation::Zero),
        Mark::SetUnlit => (CompareFunction::Always, StencilOperation::Replace),
        Mark::OnlyOnLit => (CompareFunction::NotEqual, StencilOperation::Keep),
        Mark::OnlyOnUnlit => (CompareFunction::Equal, StencilOperation::Keep),
    };
    let face = wgpu::StencilFaceState {
        compare,
        pass_op,
        ..Default::default()
    };
    wgpu::StencilState {
        front: face,
        back: face,
        read_mask: 0xff,
        write_mask: 0xff,
    }
}

pub(super) fn depth_state(write: bool, mark: Mark) -> wgpu::DepthStencilState {
    wgpu::DepthStencilState {
        format: DEPTH_FORMAT,
        depth_write_enabled: Some(write),
        depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
        stencil: stencil_state(mark),
        bias: Default::default(),
    }
}

pub(super) fn multisample_state(samples: u32) -> wgpu::MultisampleState {
    wgpu::MultisampleState {
        count: samples,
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

/// For glares, then for the ghosts of lens flares.
pub(super) fn flare_pipelines(
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
    layouts: &[&wgpu::BindGroupLayout],
    samples: u32,
) -> [wgpu::RenderPipeline; 2] {
    [("vertex_glare", true), ("vertex_ghost", false)].map(|(vertex, depth_test)| {
        flare_pipeline(device, format, layouts, vertex, depth_test, samples)
    })
}

/// Draws glares: added to the picture, seen behind nearer things only if `depth_test`.
fn flare_pipeline(
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
    layouts: &[&wgpu::BindGroupLayout],
    vertex: &str,
    depth_test: bool,
    samples: u32,
) -> wgpu::RenderPipeline {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("flare"),
        source: wgpu::ShaderSource::Wgsl(
            concat!(include_str!("../frame.wgsl"), include_str!("../flare.wgsl")).into(),
        ),
    });
    let layouts: Vec<_> = layouts.iter().map(|layout| Some(*layout)).collect();
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("flare"),
        bind_group_layouts: &layouts,
        immediate_size: 0,
    });
    let add = wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::One,
        dst_factor: wgpu::BlendFactor::One,
        operation: wgpu::BlendOperation::Add,
    };
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(vertex),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some(vertex),
            compilation_options: Default::default(),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: size_of::<Quad>() as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &QUAD_ATTRIBUTES,
            })],
        },
        primitive: Default::default(),
        depth_stencil: Some(wgpu::DepthStencilState {
            format: DEPTH_FORMAT,
            depth_write_enabled: Some(false),
            depth_compare: Some(if depth_test {
                wgpu::CompareFunction::GreaterEqual
            } else {
                wgpu::CompareFunction::Always
            }),
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: multisample_state(samples),
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fragment_quad"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState {
                    color: add,
                    alpha: add,
                }),
                write_mask: wgpu::ColorWrites::COLOR,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

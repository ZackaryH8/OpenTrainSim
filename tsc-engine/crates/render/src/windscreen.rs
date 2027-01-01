//! Raindrops on glass: a picture of the drops on each pane, and the scene they bend the view of.
//!
//! The drops are drawn into a [`DropMap`] in the glass's texture coordinates: how the water tilts,
//! and how much of a texel it covers. The glass's shader (`fragment_wet_glass`) then shows the
//! scene behind it shifted by that tilt (spec: `windscreen-rain.md`).

use bytemuck::{Pod, Zeroable};
use wgpu::util::{BufferInitDescriptor, DeviceExt};

use crate::renderer::{DEPTH_FORMAT, Uploader, layout};
use crate::texture::GpuTexture;

/// What the second texture of a glass material is called to wet it with a [`DropMap`]: this and
/// then anything. Whoever loads the model gives the map's [texture](DropMap::texture) for it.
pub const DROPS_TEXTURE: &str = "OpenTrainSimDrops";

const MAP_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
/// Texels along a side of a map. The glass of a cab takes up most of its texture.
const MAP_SIZE: u32 = 2048;
/// A map without water: level, and covering nothing.
pub(crate) const DRY: [u8; 4] = [128, 128, 0, 0];

/// One drop on a pane, in the pane's texture coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
#[repr(C)]
pub struct GlassDrop {
    /// The middle of it.
    pub at: [f32; 2],
    /// Half its length and which way that points. Shorter than `radius`, the drop is round.
    pub along: [f32; 2],
    /// Half its width.
    pub radius: f32,
}

/// The picture of the drops on one pane, on the GPU.
#[derive(Debug, Clone)]
pub struct DropMap(GpuTexture);

impl DropMap {
    /// A map without water on it.
    pub fn new(uploader: &Uploader) -> Self {
        let texture = uploader.device().create_texture(&wgpu::TextureDescriptor {
            label: Some("drops"),
            size: wgpu::Extent3d {
                width: MAP_SIZE,
                height: MAP_SIZE,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: MAP_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        Self(GpuTexture(texture.create_view(&Default::default()).into()))
    }

    /// What a material shows it with: see [`DROPS_TEXTURE`].
    pub fn texture(&self) -> GpuTexture {
        self.0.clone()
    }
}

/// A pane and the drops on it now.
#[derive(Debug, Clone, Copy)]
pub struct Windscreen<'a> {
    /// Where the drops are drawn to.
    pub map: &'a DropMap,
    /// What is on the pane.
    pub drops: &'a [GlassDrop],
}

/// The scene behind the glass, as large as the scene is drawn.
struct Behind {
    size: (u32, u32),
    view: wgpu::TextureView,
    group: wgpu::BindGroup,
}

/// Draws the maps, and keeps the picture of what is behind the glass.
pub(crate) struct WetGlass {
    drops: wgpu::RenderPipeline,
    copy: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    /// For glass that is drawn while nothing is wet. Only dry texels see it.
    nothing: wgpu::BindGroup,
    behind: Option<Behind>,
}

/// The bindings of what is behind the glass.
pub(crate) fn behind_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    let picture = wgpu::BindingType::Texture {
        sample_type: wgpu::TextureSampleType::Float { filterable: true },
        view_dimension: wgpu::TextureViewDimension::D2,
        multisampled: false,
    };
    layout(device, "behind", &[picture])
}

fn bind(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    view: &wgpu::TextureView,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("behind"),
        layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: wgpu::BindingResource::TextureView(view),
        }],
    })
}

impl WetGlass {
    /// `format` is that of the scene, `dry` any texture.
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat, dry: &GpuTexture) -> Self {
        let layout = behind_layout(device);
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("windscreen"),
            source: wgpu::ShaderSource::Wgsl(include_str!("windscreen.wgsl").into()),
        });
        let none = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("drops"),
            bind_group_layouts: &[],
            immediate_size: 0,
        });
        let one = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("copy"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let attributes = wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2, 2 => Float32];
        let instances = [Some(wgpu::VertexBufferLayout {
            array_stride: size_of::<GlassDrop>() as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &attributes,
        })];
        let pipeline = |copies: bool| {
            let (vertex, fragment) = if copies {
                ("vertex_screen", "fragment_copy")
            } else {
                ("vertex_drop", "fragment_drop")
            };
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(fragment),
                layout: Some(if copies { &one } else { &none }),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(vertex),
                    compilation_options: Default::default(),
                    buffers: if copies { &[] } else { &instances },
                },
                primitive: Default::default(),
                // In the scene's own pass, whose depths it leaves alone.
                depth_stencil: copies.then(|| wgpu::DepthStencilState {
                    format: DEPTH_FORMAT,
                    depth_write_enabled: Some(false),
                    depth_compare: Some(wgpu::CompareFunction::Always),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(fragment),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: if copies { format } else { MAP_FORMAT },
                        blend: (!copies).then_some(wgpu::BlendState::ALPHA_BLENDING),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        Self {
            drops: pipeline(false),
            copy: pipeline(true),
            nothing: bind(device, &layout, &dry.0),
            layout,
            behind: None,
        }
    }

    /// Makes the picture of what is behind the glass, if there is none of this size.
    pub fn prepare(
        &mut self,
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        size: (u32, u32),
    ) {
        if self.behind.as_ref().is_some_and(|own| own.size == size) {
            return;
        }
        let view = device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("behind the glass"),
                size: wgpu::Extent3d {
                    width: size.0,
                    height: size.1,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
                texture_binding_view_dimension: None,
            })
            .create_view(&Default::default());
        self.behind = Some(Behind {
            size,
            group: bind(device, &self.layout, &view),
            view,
        });
    }

    /// Lets go of the picture of what is behind the glass.
    pub fn forget(&mut self) {
        self.behind = None;
    }

    /// The picture to draw what is behind the glass to, once [prepared](Self::prepare).
    pub fn view(&self) -> Option<&wgpu::TextureView> {
        self.behind.as_ref().map(|own| &own.view)
    }

    /// What the shader of the glass looks through: the scene, or nothing if it is not `wet`.
    pub fn group(&self, wet: bool) -> &wgpu::BindGroup {
        let own = self.behind.as_ref().filter(|_| wet);
        own.map_or(&self.nothing, |own| &own.group)
    }

    /// Draws what is behind the glass, one sample for each pixel, into a pass that goes on from
    /// there.
    pub fn draw_behind(&self, pass: &mut wgpu::RenderPass) {
        pass.set_pipeline(&self.copy);
        pass.set_bind_group(0, self.group(true), &[]);
        pass.draw(0..3, 0..1);
    }

    /// Draws the drops of each pane into its map.
    pub fn draw_maps(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        windscreens: &[Windscreen],
    ) {
        for Windscreen { map, drops } in windscreens {
            let [r, g, b, a] = DRY.map(|byte| f64::from(byte) / 255.0);
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("drops"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &map.0.0,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color { r, g, b, a }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            if drops.is_empty() {
                continue;
            }
            let instances = device.create_buffer_init(&BufferInitDescriptor {
                label: Some("drops"),
                contents: bytemuck::cast_slice(drops),
                usage: wgpu::BufferUsages::VERTEX,
            });
            pass.set_pipeline(&self.drops);
            pass.set_vertex_buffer(0, instances.slice(..));
            pass.draw(0..6, 0..drops.len() as u32);
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_shader_is_valid() {
        let module = wgpu::naga::front::wgsl::parse_str(include_str!("windscreen.wgsl")).unwrap();
        let mut validator = wgpu::naga::valid::Validator::new(
            wgpu::naga::valid::ValidationFlags::all(),
            wgpu::naga::valid::Capabilities::empty(),
        );
        validator.validate(&module).unwrap();
    }
}

//! Rain on glass: the water on each pane, and the scene that it bends the view of.
//!
//! The water of a pane is a grid of cells in the glass's texture coordinates. Each [`GlassStep`]
//! moves it on and draws how its surface tilts into the pane's map, by which the glass's shader
//! (`fragment_wet_glass`) shifts what is behind it (spec: `windscreen-rain.md`). There is one set
//! of panes, those of the vehicle looked from, and glass shows the one its material is named for.

use bytemuck::{Pod, Zeroable};
use glam::{Mat3, Vec3};
use wgpu::util::{BufferInitDescriptor, DeviceExt};

use crate::renderer::{DEPTH_FORMAT, Uploader, layout};
use crate::texture::GpuTexture;

/// The most panes that get wet.
pub const PANES: usize = 8;
/// Cells along a side of the grid.
const GRID: u32 = 512;
const WATER: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const LANDING: wgpu::TextureFormat = wgpu::TextureFormat::Rg8Unorm;
const MAP: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
/// One map for each pane, and one for glass that is none.
pub(crate) const MAPS: usize = PANES + 1;
/// A map without water: level.
const LEVEL: wgpu::Color = wgpu::Color {
    r: 128.0 / 255.0,
    g: 128.0 / 255.0,
    b: 1.0,
    a: 0.0,
};
/// What glass shows that the vehicle has no pane for. The original gives it no texture, which
/// Direct3D 9 reads as black, so that it bends the view as far as it goes.
const MISSING: wgpu::Color = wgpu::Color::BLACK;
/// No water, which stands still.
const DRY: wgpu::Color = wgpu::Color {
    r: 0.0,
    g: 128.0 / 255.0,
    b: 128.0 / 255.0,
    a: 0.0,
};
/// What pulls at the water, metres a second squared, and how much of the air's push does.
const GRAVITY: Vec3 = Vec3::new(0.0, -9.81, 0.0);
const AIR_SHARE: f32 = 0.4;

/// What one pane needs for a step.
#[derive(Debug, Clone, Copy)]
pub struct GlassPane<'a> {
    /// When each of two blades passes each place, two bytes each from the last place to the first.
    /// Without it nothing wipes the pane.
    pub mask: Option<&'a GpuTexture>,
    /// Which way the glass faces, in its model's axes, with alpha 1 where there is glass.
    pub normals: Option<&'a GpuTexture>,
    /// For each cell 255 less what lands there, and a random number.
    pub landing: &'a [[u8; 2]],
    /// Of each blade, where it was at the last step and where it is now, 0 to 1.
    pub blades: [[f32; 2]; 2],
}

/// One step of the water on all panes.
#[derive(Debug, Clone)]
pub struct GlassStep<'a> {
    /// They are dry before it.
    pub anew: bool,
    pub panes: Vec<GlassPane<'a>>,
    /// The axes of the model that the glass is in.
    pub axes: Mat3,
    /// The wind less the vehicle's own speed, in the world's axes.
    pub air: Vec3,
    /// How hard it rains on the glass, 0 to 1.
    pub density: f32,
    /// What each cell loses.
    pub evaporation: f32,
}

/// `Pane` of the shader.
#[derive(Clone, Copy, Pod, Zeroable)]
#[repr(C)]
struct PaneUniform {
    axes: [[f32; 4]; 3],
    force: [f32; 4],
    blades: [[f32; 4]; 2],
    density: f32,
    evaporation: f32,
    has_mask: u32,
    has_normals: u32,
}

/// The pane that a material's name says it is, from 0: `weatherglass_1` is the first. As the C
/// library reads numbers, one that begins with 0 is octal, or hexadecimal or binary after `0x` and
/// `0b`. What follows the number does not count.
pub(crate) fn pane_of(material: &str) -> Option<usize> {
    let name = material.to_ascii_lowercase();
    let number = name.strip_prefix("weatherglass_")?;
    let (radix, digits) = match number.as_bytes() {
        [b'0', b'x', ..] => (16, &number[2..]),
        [b'0', b'b', ..] => (2, &number[2..]),
        [b'0', ..] => (8, &number[1..]),
        _ => (10, number),
    };
    let digits = digits.chars().map_while(|digit| digit.to_digit(radix));
    let number = digits.fold(0_u32, |number, digit| {
        number.wrapping_mul(radix).wrapping_add(digit)
    });
    let pane = number.checked_sub(1)? as usize;
    (pane < PANES).then_some(pane)
}

fn picture(
    device: &wgpu::Device,
    label: &str,
    size: (u32, u32),
    format: wgpu::TextureFormat,
    usage: wgpu::TextureUsages,
) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: size.0,
            height: size.1,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: usage | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
        texture_binding_view_dimension: None,
    })
}

/// How the water on each pane tilts, and last what glass shows that is none. They are filled once
/// a frame has been drawn.
pub(crate) fn maps(device: &wgpu::Device) -> [GpuTexture; MAPS] {
    std::array::from_fn(|_| {
        let usage = wgpu::TextureUsages::RENDER_ATTACHMENT;
        let map = picture(device, "water tilt", (GRID, GRID), MAP, usage);
        GpuTexture(map.create_view(&Default::default()).into())
    })
}

/// The water on a pane.
struct Pool {
    water: wgpu::TextureView,
    landing: wgpu::Texture,
}

/// The scene behind the glass, as large as the scene is drawn.
struct Behind {
    size: (u32, u32),
    view: wgpu::TextureView,
    group: wgpu::BindGroup,
}

/// Moves the water on, and keeps the picture of what is behind the glass.
pub(crate) struct WetGlass {
    moves: wgpu::RenderPipeline,
    tilts: wgpu::RenderPipeline,
    copy: wgpu::RenderPipeline,
    pane_layout: wgpu::BindGroupLayout,
    behind_layout: wgpu::BindGroupLayout,
    pools: Vec<Pool>,
    /// Where the water moves to. It changes places with that of the pane afterwards.
    spare: Option<wgpu::TextureView>,
    /// How many maps the vehicle has panes for. All, until there is a vehicle.
    panes: usize,
    /// How many maps were made level, if they have been filled.
    level: Option<usize>,
    behind: Option<Behind>,
}

const PICTURE: wgpu::BindingType = wgpu::BindingType::Texture {
    sample_type: wgpu::TextureSampleType::Float { filterable: true },
    view_dimension: wgpu::TextureViewDimension::D2,
    multisampled: false,
};

/// The bindings of what is behind the glass.
pub(crate) fn behind_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    layout(device, "behind", &[PICTURE])
}

/// Begins a pass that draws all of `view`.
fn over<'a>(
    encoder: &'a mut wgpu::CommandEncoder,
    view: &wgpu::TextureView,
    colour: wgpu::Color,
) -> wgpu::RenderPass<'a> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("windscreen"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(colour),
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    })
}

impl WetGlass {
    /// `format` is that of the scene.
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let uniform = wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        };
        let bindings = [uniform, PICTURE, PICTURE, PICTURE, PICTURE];
        let pane_layout = layout(device, "pane", &bindings);
        let behind_layout = behind_layout(device);
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("windscreen"),
            source: wgpu::ShaderSource::Wgsl(include_str!("windscreen.wgsl").into()),
        });
        let pipeline = |fragment, bindings: &wgpu::BindGroupLayout, format, in_scene: bool| {
            let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(fragment),
                bind_group_layouts: &[Some(bindings)],
                immediate_size: 0,
            });
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(fragment),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vertex_screen"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                primitive: Default::default(),
                // In the scene's own pass, whose depths it leaves alone.
                depth_stencil: in_scene.then(|| wgpu::DepthStencilState {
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
                        format,
                        blend: None,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        Self {
            moves: pipeline("fragment_move", &pane_layout, WATER, false),
            tilts: pipeline("fragment_tilt", &pane_layout, MAP, false),
            copy: pipeline("fragment_copy", &behind_layout, format, true),
            pane_layout,
            behind_layout,
            pools: Vec::new(),
            spare: None,
            panes: MAPS,
            level: None,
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
        let usage = wgpu::TextureUsages::RENDER_ATTACHMENT;
        let view = picture(device, "behind the glass", size, format, usage)
            .create_view(&Default::default());
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("behind"),
            layout: &self.behind_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view),
            }],
        });
        self.behind = Some(Behind { size, view, group });
    }

    /// Lets go of the picture of what is behind the glass.
    pub fn forget(&mut self) {
        self.behind = None;
    }

    /// The picture to draw what is behind the glass to, once [prepared](Self::prepare).
    pub fn view(&self) -> Option<&wgpu::TextureView> {
        self.behind.as_ref().map(|own| &own.view)
    }

    /// What the shader of the glass looks through.
    pub fn group(&self) -> Option<&wgpu::BindGroup> {
        self.behind.as_ref().map(|own| &own.group)
    }

    /// Draws what is behind the glass, one sample for each pixel, into a pass that goes on from
    /// there.
    pub fn draw_behind(&self, pass: &mut wgpu::RenderPass) {
        pass.set_pipeline(&self.copy);
        pass.set_bind_group(0, self.group(), &[]);
        pass.draw(0..3, 0..1);
    }

    /// Moves the water on, if it is time to. Without deferred mode glass stays dry.
    pub fn step(
        &mut self,
        uploader: &Uploader,
        encoder: &mut wgpu::CommandEncoder,
        deferred: bool,
        step: Option<&GlassStep>,
    ) {
        let anew = step.is_some_and(|step| step.anew);
        if let Some(step) = step {
            self.panes = step.panes.len().min(PANES);
        }
        // Without deferred mode the glass does not look at its map.
        let level = if deferred { self.panes } else { MAPS };
        if anew || self.level != Some(level) {
            for (number, map) in uploader.water_maps.iter().enumerate() {
                let filled = if number < level { LEVEL } else { MISSING };
                over(encoder, &map.0, filled);
            }
            self.level = Some(level);
        }
        if !deferred {
            self.pools.clear();
            return;
        }
        let Some(step) = step else { return };
        let device = uploader.device();
        let water = || {
            let mut usage = wgpu::TextureUsages::RENDER_ATTACHMENT;
            if cfg!(test) {
                usage |= wgpu::TextureUsages::COPY_SRC;
            }
            picture(device, "water", (GRID, GRID), WATER, usage).create_view(&Default::default())
        };
        while self.pools.len() < step.panes.len().min(PANES) {
            let usage = wgpu::TextureUsages::COPY_DST;
            let pool = Pool {
                water: water(),
                landing: picture(device, "landing", (GRID, GRID), LANDING, usage),
            };
            over(encoder, &pool.water, DRY);
            self.pools.push(pool);
        }
        if anew {
            for pool in &self.pools {
                over(encoder, &pool.water, DRY);
            }
        }
        let mut spare = self.spare.take().unwrap_or_else(water);
        let panes = step.panes.iter().zip(&mut self.pools);
        for ((pane, pool), map) in panes.zip(&uploader.water_maps) {
            if pane.landing.len() < (GRID * GRID) as usize {
                continue;
            }
            uploader.queue.write_texture(
                pool.landing.as_image_copy(),
                bytemuck::cast_slice(pane.landing),
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(GRID * 2),
                    rows_per_image: None,
                },
                pool.landing.size(),
            );
            let uniform = device.create_buffer_init(&BufferInitDescriptor {
                label: Some("pane"),
                contents: bytemuck::bytes_of(&uniform(step, pane)),
                usage: wgpu::BufferUsages::UNIFORM,
            });
            let landing = pool.landing.create_view(&Default::default());
            let group = |water: &wgpu::TextureView| {
                let mask = pane.mask.unwrap_or(&uploader.white);
                let normals = pane.normals.unwrap_or(&uploader.flat_normal);
                let pictures = [water, &landing, &mask.0, &normals.0];
                let pictures = pictures.map(wgpu::BindingResource::TextureView);
                let resources = std::iter::once(uniform.as_entire_binding()).chain(pictures);
                let entries: Vec<_> = (0..)
                    .zip(resources)
                    .map(|(binding, resource)| wgpu::BindGroupEntry { binding, resource })
                    .collect();
                device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("pane"),
                    layout: &self.pane_layout,
                    entries: &entries,
                })
            };
            let passes = [
                (&self.moves, &pool.water, &spare),
                (&self.tilts, &spare, &map.0),
            ];
            for (pipeline, from, to) in passes {
                let mut pass = over(encoder, to, DRY);
                pass.set_pipeline(pipeline);
                pass.set_bind_group(0, &group(from), &[]);
                pass.draw(0..3, 0..1);
            }
            std::mem::swap(&mut spare, &mut pool.water);
        }
        self.spare = Some(spare);
    }
}

fn uniform(step: &GlassStep, pane: &GlassPane) -> PaneUniform {
    /// So that a blade at its end is never where the mask says never.
    const LAST: f32 = 65534.0 / 65535.0;
    let blades = pane.blades.map(|blade| {
        let [before, now] = blade.map(|place| place * LAST);
        [before.min(now), before.max(now), now, 0.0]
    });
    PaneUniform {
        axes: step.axes.to_cols_array_2d().map(|[x, y, z]| [x, y, z, 0.0]),
        force: (GRAVITY + step.air * AIR_SHARE).extend(0.0).to_array(),
        blades,
        density: step.density,
        evaporation: step.evaporation,
        has_mask: pane.mask.is_some().into(),
        has_normals: pane.normals.is_some().into(),
    }
}

#[cfg(test)]
mod tests;

//! Flat rectangles, text and pictures drawn over a finished frame, for menus and the HUD.

use std::collections::HashMap;

use bytemuck::{Pod, Zeroable};

use crate::Renderer;

/// Liberation Sans Regular (SIL Open Font License).
const FONT: &[u8] = include_bytes!("../fonts/LiberationSans-Regular.ttf");
/// Pixels the glyphs are rasterised at; other sizes scale these.
const RASTER: f32 = 40.0;
const ATLAS: u32 = 1024;
/// Empty pixels round each glyph so that scaling does not bleed its neighbours in.
const PAD: u32 = 2;

/// Where a glyph is in the atlas and how to place it.
#[derive(Clone, Copy)]
struct Glyph {
    /// Atlas pixels: left, top, width, height.
    area: [u32; 4],
    /// From the pen to the glyph's left, and from the baseline up to its top, at `RASTER`.
    left: f32,
    top: f32,
    advance: f32,
}

#[derive(Clone, Copy, Pod, Zeroable)]
#[repr(C)]
struct Vertex {
    position: [f32; 2],
    uv: [f32; 2],
    colour: [f32; 4],
}

/// A picture given to [`Overlay::image`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Image(usize);

pub struct Overlay {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    /// The font's atlas first, then each picture.
    textures: Vec<wgpu::BindGroup>,
    /// The sizes of the pictures, in pixels, by `Image`.
    sizes: Vec<(u32, u32)>,
    /// The texture of each run of vertices, with where the run starts.
    runs: Vec<(usize, usize)>,
    buffer: wgpu::Buffer,
    capacity: usize,
    glyphs: HashMap<char, Glyph>,
    /// A solid spot in the atlas, for rectangles.
    solid: [f32; 2],
    /// Pixels from the top of a line to its baseline, at `RASTER`.
    ascent: f32,
    /// In pixels from the top left; made into clip space when drawn.
    vertices: Vec<Vertex>,
}

impl Overlay {
    pub fn new(renderer: &Renderer) -> Self {
        let device = renderer.device();
        let font = fontdue::Font::from_bytes(FONT, fontdue::FontSettings::default())
            .expect("the built-in font is valid");
        let ascent = font
            .horizontal_line_metrics(RASTER)
            .map_or(RASTER * 0.9, |metrics| metrics.ascent);
        let mut pixels = vec![0_u8; (ATLAS * ATLAS) as usize];
        let mut glyphs = HashMap::new();
        let (mut x, mut y, mut row) = (PAD, PAD, 0);
        for character in (' '..='~').chain(['?', '\u{b0}', '\u{2013}', '\u{2014}', '\u{2019}']) {
            let (metrics, coverage) = font.rasterize(character, RASTER);
            let (width, height) = (metrics.width as u32, metrics.height as u32);
            if x + width + PAD > ATLAS {
                (x, y, row) = (PAD, y + row + PAD, 0);
            }
            if y + height + PAD > ATLAS {
                break;
            }
            for line in 0..height {
                let from = (line * width) as usize;
                let to = ((y + line) * ATLAS + x) as usize;
                pixels[to..to + width as usize]
                    .copy_from_slice(&coverage[from..from + width as usize]);
            }
            glyphs.insert(
                character,
                Glyph {
                    area: [x, y, width, height],
                    left: metrics.xmin as f32,
                    top: (metrics.height as i32 + metrics.ymin) as f32,
                    advance: metrics.advance_width,
                },
            );
            x += width + PAD;
            row = row.max(height);
        }
        // A solid block for rectangles, in the last corner of the atlas.
        let solid = ATLAS - 8;
        for line in solid..ATLAS {
            let at = (line * ATLAS + solid) as usize;
            pixels[at..at + 8].fill(255);
        }
        // White, with the coverage as alpha, so that glyphs and pictures share one shader.
        let pixels: Vec<u8> = pixels.iter().flat_map(|&a| [255, 255, 255, a]).collect();
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("overlay"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let atlas = bind(renderer, &layout, &sampler, (ATLAS, ATLAS), &pixels);
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("overlay"),
            source: wgpu::ShaderSource::Wgsl(include_str!("overlay.wgsl").into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let attributes = wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2, 2 => Float32x4];
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("overlay"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: size_of::<Vertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &attributes,
                })],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: renderer.format(),
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        Self {
            pipeline,
            layout,
            sampler,
            textures: vec![atlas],
            sizes: Vec::new(),
            runs: Vec::new(),
            buffer: vertex_buffer(device, 1024),
            capacity: 1024,
            glyphs,
            solid: [(solid + 4) as f32 / ATLAS as f32; 2],
            ascent,
            vertices: Vec::new(),
        }
    }

    /// Forgets everything drawn so far; call at the start of each frame.
    pub fn clear(&mut self) {
        self.vertices.clear();
        self.runs.clear();
    }

    /// Takes a picture to draw with [`sprite`](Self::sprite): `rgba` is `width × height` pixels
    /// of four bytes, rows from the top.
    pub fn image(&mut self, renderer: &Renderer, width: u32, height: u32, rgba: &[u8]) -> Image {
        debug_assert_eq!(rgba.len(), (width * height * 4) as usize);
        self.textures.push(bind(
            renderer,
            &self.layout,
            &self.sampler,
            (width, height),
            rgba,
        ));
        self.sizes.push((width, height));
        Image(self.sizes.len() - 1)
    }

    /// The part `from` of a picture (left, top, width, height in its pixels), drawn over `to`
    /// (the same, on the screen) and multiplied by `tint`.
    pub fn sprite(&mut self, image: Image, from: [f32; 4], to: [f32; 4], tint: [f32; 4]) {
        let Some(&(width, height)) = self.sizes.get(image.0) else {
            return;
        };
        let (width, height) = (width as f32, height as f32);
        let [x, y, w, h] = to;
        let uv = [
            from[0] / width,
            from[1] / height,
            from[2] / width,
            from[3] / height,
        ];
        self.use_texture(image.0 + 1);
        self.push_quad([x, y, x + w, y + h], uv, tint);
    }

    /// A filled rectangle, in pixels from the top left.
    pub fn rect(&mut self, x: f32, y: f32, width: f32, height: f32, colour: [f32; 4]) {
        let [u, v] = self.solid;
        self.quad([x, y, x + width, y + height], [u, v, 0.0, 0.0], colour);
    }

    /// Text with the top of its line at `y`, `size` pixels tall from one line to the next.
    /// Returns the width in pixels. Characters the font lacks show as `?`.
    pub fn text(&mut self, x: f32, y: f32, size: f32, colour: [f32; 4], text: &str) -> f32 {
        let scale = size / RASTER;
        let mut pen = x;
        for character in text.chars() {
            let Some(glyph) = self.glyph(character) else {
                continue;
            };
            let [left, top, width, height] = glyph.area;
            if width > 0 && height > 0 {
                let (x0, y0) = (
                    pen + glyph.left * scale,
                    y + (self.ascent - glyph.top) * scale,
                );
                let atlas = ATLAS as f32;
                self.quad(
                    [
                        x0,
                        y0,
                        x0 + width as f32 * scale,
                        y0 + height as f32 * scale,
                    ],
                    [
                        left as f32 / atlas,
                        top as f32 / atlas,
                        width as f32 / atlas,
                        height as f32 / atlas,
                    ],
                    colour,
                );
            }
            pen += glyph.advance * scale;
        }
        pen - x
    }

    /// How wide [`text`](Self::text) would be.
    pub fn text_width(&self, size: f32, text: &str) -> f32 {
        text.chars()
            .filter_map(|character| self.glyph(character))
            .map(|glyph| glyph.advance)
            .sum::<f32>()
            * size
            / RASTER
    }

    fn glyph(&self, character: char) -> Option<Glyph> {
        self.glyphs
            .get(&character)
            .or_else(|| self.glyphs.get(&'?'))
            .copied()
    }

    /// `uv` is left, top, width, height in the atlas.
    fn quad(&mut self, corners: [f32; 4], uv: [f32; 4], colour: [f32; 4]) {
        self.use_texture(0);
        self.push_quad(corners, uv, colour);
    }

    /// Starts a new run of vertices if the last one draws from another texture.
    fn use_texture(&mut self, texture: usize) {
        if self.runs.last().is_none_or(|&(last, _)| last != texture) {
            self.runs.push((texture, self.vertices.len()));
        }
    }

    fn push_quad(&mut self, [x0, y0, x1, y1]: [f32; 4], uv: [f32; 4], colour: [f32; 4]) {
        let [u, v, du, dv] = uv;
        let corner = |x, y, u, v| Vertex {
            position: [x, y],
            uv: [u, v],
            colour,
        };
        let (a, b) = (corner(x0, y0, u, v), corner(x1, y0, u + du, v));
        let (c, d) = (corner(x0, y1, u, v + dv), corner(x1, y1, u + du, v + dv));
        self.vertices.extend([a, b, c, b, d, c]);
    }

    /// Draws what was added since [`clear`](Self::clear) over `view`, which is `size` pixels.
    pub fn draw(&mut self, renderer: &Renderer, view: &wgpu::TextureView, size: (u32, u32)) {
        if self.vertices.is_empty() {
            return;
        }
        let (width, height) = (size.0 as f32, size.1 as f32);
        let clip: Vec<Vertex> = self
            .vertices
            .iter()
            .map(|vertex| Vertex {
                position: [
                    vertex.position[0] / width * 2.0 - 1.0,
                    1.0 - vertex.position[1] / height * 2.0,
                ],
                ..*vertex
            })
            .collect();
        if clip.len() > self.capacity {
            self.capacity = clip.len().next_power_of_two();
            self.buffer = vertex_buffer(renderer.device(), self.capacity);
        }
        renderer
            .queue()
            .write_buffer(&self.buffer, 0, bytemuck::cast_slice(&clip));
        let mut encoder = renderer
            .device()
            .create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("overlay"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_vertex_buffer(0, self.buffer.slice(..));
            for (index, &(texture, start)) in self.runs.iter().enumerate() {
                let end = self
                    .runs
                    .get(index + 1)
                    .map_or(clip.len(), |&(_, next)| next);
                pass.set_bind_group(0, &self.textures[texture], &[]);
                pass.draw(start as u32..end as u32, 0..1);
            }
        }
        renderer.queue().submit([encoder.finish()]);
    }
}

/// Puts `rgba` on the GPU, ready to be drawn from.
fn bind(
    renderer: &Renderer,
    layout: &wgpu::BindGroupLayout,
    sampler: &wgpu::Sampler,
    (width, height): (u32, u32),
    rgba: &[u8],
) -> wgpu::BindGroup {
    let device = renderer.device();
    let size = wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    };
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("overlay picture"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    renderer.queue().write_texture(
        texture.as_image_copy(),
        rgba,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(width * 4),
            rows_per_image: Some(height),
        },
        size,
    );
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("overlay"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(
                    &texture.create_view(&Default::default()),
                ),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    })
}

fn vertex_buffer(device: &wgpu::Device, vertices: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("overlay"),
        size: (vertices * size_of::<Vertex>()) as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

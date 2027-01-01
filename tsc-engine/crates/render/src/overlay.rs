//! Flat rectangles, text and pictures drawn over a finished frame, for menus and the HUD.

use std::collections::HashMap;

use bytemuck::{Pod, Zeroable};

use crate::Renderer;

mod shapes;

/// Liberation Sans (SIL Open Font License), regular and bold.
const FONTS: [&[u8]; 2] = [
    include_bytes!("../fonts/LiberationSans-Regular.ttf"),
    include_bytes!("../fonts/LiberationSans-Bold.ttf"),
];
const ATLAS: u32 = 1024;
/// Empty pixels round each glyph so that filtering does not bleed its neighbours in.
const PAD: u32 = 2;
/// Radius of the disc that rounded corners are cut from, pixels of the atlas.
const DISC: u32 = 32;

/// A typeface: one of the built-in two, or one given to [`Overlay::font`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Font(usize);

impl Font {
    pub const REGULAR: Self = Self(0);
    pub const BOLD: Self = Self(1);
}

/// Where a glyph is in the atlas and how to place it.
#[derive(Clone, Copy)]
struct Glyph {
    /// Atlas pixels: left, top, width, height.
    area: [u32; 4],
    /// From the pen to the glyph's left, and from the baseline up to its top, pixels.
    left: f32,
    top: f32,
    advance: f32,
}

/// The glyphs rasterised so far, each at the size it is drawn at, packed in rows.
struct Atlas {
    fonts: Vec<fontdue::Font>,
    /// How far the letters of each reach above and below the baseline, as shares of their size.
    extents: Vec<[f32; 2]>,
    texture: wgpu::Texture,
    glyphs: HashMap<(char, Font, u16), Glyph>,
    /// Where the next glyph goes, and the height of its row.
    next: [u32; 3],
    /// Glyphs not yet on the GPU, with their coverage.
    pending: Vec<([u32; 4], Vec<u8>)>,
    /// No room was left; start over at the next frame.
    full: bool,
}

impl Atlas {
    /// The first row free for glyphs, below the disc and the solid block.
    const FIRST: u32 = DISC * 2 + PAD * 2;

    fn character(&self, character: char, font: Font) -> char {
        if self.fonts[font.0].lookup_glyph_index(character) == 0 {
            '?'
        } else {
            character
        }
    }

    fn glyph(&mut self, character: char, font: Font, size: u16) -> Option<Glyph> {
        let character = self.character(character, font);
        if let Some(&glyph) = self.glyphs.get(&(character, font, size)) {
            return Some(glyph);
        }
        let (metrics, coverage) = self.fonts[font.0].rasterize(character, f32::from(size));
        let (width, height) = (metrics.width as u32, metrics.height as u32);
        let [mut x, mut y, mut row] = self.next;
        if x + width + PAD > ATLAS {
            (x, y, row) = (PAD, y + row + PAD, 0);
        }
        if y + height + PAD > ATLAS {
            self.full = true;
            return None;
        }
        self.next = [x + width + PAD, y, row.max(height)];
        let glyph = Glyph {
            area: [x, y, width, height],
            left: metrics.xmin as f32,
            top: (metrics.height as i32 + metrics.ymin) as f32,
            advance: metrics.advance_width,
        };
        if width > 0 && height > 0 {
            self.pending.push((glyph.area, coverage));
        }
        self.glyphs.insert((character, font, size), glyph);
        Some(glyph)
    }

    fn clear(&mut self) {
        self.glyphs.clear();
        self.pending.clear();
        self.next = [PAD, Self::FIRST, 0];
        self.full = false;
    }

    /// Writes `coverage` to the GPU as white with that alpha, so that glyphs and pictures share
    /// one shader.
    fn write(
        queue: &wgpu::Queue,
        texture: &wgpu::Texture,
        [x, y, width, height]: [u32; 4],
        coverage: &[u8],
    ) {
        let pixels: Vec<u8> = coverage.iter().flat_map(|&a| [255, 255, 255, a]).collect();
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                origin: wgpu::Origin3d { x, y, z: 0 },
                ..texture.as_image_copy()
            },
            &pixels,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(width * 4),
                rows_per_image: Some(height),
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
    }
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

/// Vertices that draw from one texture inside one rectangle.
#[derive(Clone, Copy)]
struct Run {
    texture: usize,
    clip: Option<[f32; 4]>,
    /// Its first vertex.
    start: usize,
}

pub struct Overlay {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    /// The font's atlas first, then each picture.
    textures: Vec<wgpu::BindGroup>,
    /// The sizes of the pictures, in pixels, by `Image`.
    sizes: Vec<(u32, u32)>,
    runs: Vec<Run>,
    /// Nothing outside is drawn: left, top, right and bottom in pixels.
    clip: Option<[f32; 4]>,
    buffer: wgpu::Buffer,
    capacity: usize,
    atlas: Atlas,
    /// A solid spot in the atlas, for rectangles.
    solid: [f32; 2],
    /// In pixels from the top left; made into clip space when drawn.
    vertices: Vec<Vertex>,
}

impl Overlay {
    pub fn new(renderer: &Renderer) -> Self {
        let device = renderer.device();
        let fonts = FONTS.map(|bytes| {
            fontdue::Font::from_bytes(bytes, fontdue::FontSettings::default())
                .expect("the built-in font is valid")
        });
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
        let (texture, atlas_group) = bind(
            renderer,
            &layout,
            &sampler,
            (ATLAS, ATLAS),
            &vec![0; (ATLAS * ATLAS * 4) as usize],
        );
        // An anti-aliased disc for rounded corners, and a solid block for rectangles.
        let radius = DISC as f32;
        let disc: Vec<u8> = (0..(DISC * 2).pow(2))
            .map(|at| {
                let (x, y) = ((at % (DISC * 2)) as f32, (at / (DISC * 2)) as f32);
                let out = (x + 0.5 - radius).hypot(y + 0.5 - radius);
                ((radius - out + 0.5).clamp(0.0, 1.0) * 255.0) as u8
            })
            .collect();
        Atlas::write(
            renderer.queue(),
            &texture,
            [0, 0, DISC * 2, DISC * 2],
            &disc,
        );
        let solid = DISC * 2 + PAD;
        Atlas::write(renderer.queue(), &texture, [solid, 0, 8, 8], &[255; 64]);
        let mut atlas = Atlas {
            extents: fonts.iter().map(shapes::extents_of).collect(),
            fonts: fonts.into(),
            texture,
            glyphs: HashMap::new(),
            next: [0; 3],
            pending: Vec::new(),
            full: false,
        };
        atlas.clear();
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
            textures: vec![atlas_group],
            sizes: Vec::new(),
            runs: Vec::new(),
            clip: None,
            buffer: vertex_buffer(device, 1024),
            capacity: 1024,
            atlas,
            solid: [(solid + 4) as f32 / ATLAS as f32, 4.0 / ATLAS as f32],
            vertices: Vec::new(),
        }
    }

    /// Forgets everything drawn so far; call at the start of each frame.
    pub fn clear(&mut self) {
        self.vertices.clear();
        self.runs.clear();
        self.clip = None;
        if self.atlas.full {
            self.atlas.clear();
        }
    }

    /// Takes a picture to draw with [`sprite`](Self::sprite): `rgba` is `width × height` pixels
    /// of four bytes, rows from the top.
    pub fn image(&mut self, renderer: &Renderer, width: u32, height: u32, rgba: &[u8]) -> Image {
        debug_assert_eq!(rgba.len(), (width * height * 4) as usize);
        let (_, group) = bind(renderer, &self.layout, &self.sampler, (width, height), rgba);
        self.textures.push(group);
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

    /// A filled rectangle with its corners rounded to `radius` pixels.
    pub fn round_rect(
        &mut self,
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        radius: f32,
        colour: [f32; 4],
    ) {
        let r = radius.min(width / 2.0).min(height / 2.0).floor();
        if r < 1.0 {
            self.rect(x, y, width, height, colour);
            return;
        }
        self.rect(x + r, y, width - 2.0 * r, height, colour);
        self.rect(x, y + r, r, height - 2.0 * r, colour);
        self.rect(x + width - r, y + r, r, height - 2.0 * r, colour);
        let half = DISC as f32 / ATLAS as f32;
        for (column, left) in [x, x + width - r].into_iter().enumerate() {
            for (row, top) in [y, y + height - r].into_iter().enumerate() {
                let uv = [column as f32 * half, row as f32 * half, half, half];
                self.quad([left, top, left + r, top + r], uv, colour);
            }
        }
    }

    /// Text with the top of its line at `y`, `size` pixels tall from one line to the next.
    /// Returns the width in pixels. Characters the font lacks show as `?`.
    pub fn text(&mut self, x: f32, y: f32, size: f32, colour: [f32; 4], text: &str) -> f32 {
        self.text_in(Font::REGULAR, x, y, size, colour, text)
    }

    /// [`text`](Self::text) in bold.
    pub fn bold(&mut self, x: f32, y: f32, size: f32, colour: [f32; 4], text: &str) -> f32 {
        self.text_in(Font::BOLD, x, y, size, colour, text)
    }

    /// [`text`](Self::text) in any typeface.
    pub fn text_in(
        &mut self,
        font: Font,
        x: f32,
        y: f32,
        size: f32,
        colour: [f32; 4],
        text: &str,
    ) -> f32 {
        let size = pixel_size(size);
        let ascent = self.ascent(font, size);
        let baseline = (y + ascent).round();
        let mut pen = x;
        for character in text.chars() {
            let Some(glyph) = self.atlas.glyph(character, font, size) else {
                continue;
            };
            let [left, top, width, height] = glyph.area;
            if width > 0 && height > 0 {
                // Whole pixels, so that the glyph is not smeared over two.
                let (x0, y0) = ((pen + glyph.left).round(), baseline - glyph.top);
                let atlas = ATLAS as f32;
                self.quad(
                    [x0, y0, x0 + width as f32, y0 + height as f32],
                    [
                        left as f32 / atlas,
                        top as f32 / atlas,
                        width as f32 / atlas,
                        height as f32 / atlas,
                    ],
                    colour,
                );
            }
            pen += glyph.advance;
        }
        pen - x
    }

    /// How wide [`text`](Self::text) would be.
    pub fn text_width(&self, size: f32, text: &str) -> f32 {
        self.width_in(Font::REGULAR, size, text)
    }

    /// How wide [`bold`](Self::bold) would be.
    pub fn bold_width(&self, size: f32, text: &str) -> f32 {
        self.width_in(Font::BOLD, size, text)
    }

    /// How wide [`text_in`](Self::text_in) would be.
    pub fn width_in(&self, font: Font, size: f32, text: &str) -> f32 {
        let size = f32::from(pixel_size(size));
        let face = &self.atlas.fonts[font.0];
        text.chars()
            .map(|character| {
                face.metrics(self.atlas.character(character, font), size)
                    .advance_width
            })
            .sum()
    }

    /// `uv` is left, top, width, height in the atlas.
    fn quad(&mut self, corners: [f32; 4], uv: [f32; 4], colour: [f32; 4]) {
        self.use_texture(0);
        self.push_quad(corners, uv, colour);
    }

    /// Starts a new run of vertices if the last one draws from another texture or is clipped
    /// otherwise.
    fn use_texture(&mut self, texture: usize) {
        let clip = self.clip;
        let same = |last: &Run| last.texture == texture && last.clip == clip;
        if !self.runs.last().is_some_and(same) {
            self.runs.push(Run {
                texture,
                clip,
                start: self.vertices.len(),
            });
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
        for (area, coverage) in self.atlas.pending.drain(..) {
            Atlas::write(renderer.queue(), &self.atlas.texture, area, &coverage);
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
            for (index, run) in self.runs.iter().enumerate() {
                let end = self
                    .runs
                    .get(index + 1)
                    .map_or(clip.len(), |next| next.start);
                let Some([x, y, w, h]) = shapes::scissor(run.clip, size) else {
                    continue;
                };
                pass.set_scissor_rect(x, y, w, h);
                pass.set_bind_group(0, &self.textures[run.texture], &[]);
                pass.draw(run.start as u32..end as u32, 0..1);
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
) -> (wgpu::Texture, wgpu::BindGroup) {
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
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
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
    });
    (texture, group)
}

/// The whole pixel size glyphs are rasterised at.
fn pixel_size(size: f32) -> u16 {
    size.round().clamp(6.0, 200.0) as u16
}

fn vertex_buffer(device: &wgpu::Device, vertices: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("overlay"),
        size: (vertices * size_of::<Vertex>()) as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

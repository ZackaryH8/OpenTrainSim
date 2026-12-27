//! Models on the GPU: vertices, materials, and where each copy of a model stands.

use std::collections::HashMap;

use assets::{AlphaBlend, Material, Model, NamedShaders, Technique};
use bytemuck::{Pod, Zeroable};
use glam::{DVec3, Mat3, Mat4, Quat, Vec2, Vec3};
use wgpu::util::DeviceExt;

use crate::camera::View;
use crate::renderer::Uploader;
use crate::stages::{MAX_TEXTURES, StageProgram, later_passes, textures_used};
use crate::texture::GpuTexture;

/// Where a copy of a model stands in the world.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placement {
    pub position: DVec3,
    /// The directions of the model's X, Y and Z in the world, as long as it is stretched.
    pub axes: Mat3,
}

#[derive(Clone, Copy, Pod, Zeroable)]
#[repr(C)]
pub(crate) struct GpuVertex {
    position: [f32; 3],
    normal: [f32; 3],
    uv: [[f32; 2]; 2],
    tangent: [f32; 3],
    colour: [u8; 4],
    /// The third and fourth sets, which only named shaders use.
    more_uv: [[f32; 2]; 2],
}

impl GpuVertex {
    // 6 to 10 are the instance's.
    pub const ATTRIBUTES: [wgpu::VertexAttribute; 8] = wgpu::vertex_attr_array![
        0 => Float32x3, 1 => Float32x3, 2 => Float32x2, 3 => Float32x2, 4 => Float32x3,
        5 => Unorm8x4, 11 => Float32x2, 12 => Float32x2
    ];
}

#[derive(Clone, Copy, Pod, Zeroable)]
#[repr(C)]
pub(crate) struct MaterialUniform {
    specular_power: f32,
    specular_exponent: f32,
    reflection: f32,
    alpha_test: f32,
    highlight_mask: f32,
    reflection_mask: f32,
    scroll: [f32; 2],
    stages: StageProgram,
}

/// The looks we can draw.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Look {
    /// Lit, and blended by how much of a pixel it covers.
    Wire,
    Lit,
    Unlit,
    /// A decal on an unlit surface: the texture as it is, without the corners' colours.
    UnlitDecal,
    /// With a second texture that says how much ambient light gets there.
    LightMapped,
    /// With highlights and reflections.
    Glossy,
    /// As [`Glossy`](Self::Glossy), with a normal map.
    Bumped,
    Glass,
    /// By the texture stages of one of the game's named shaders.
    Stages,
}

/// The shader name of a material for wires. Their corners are on the middle line, which the normal
/// points along. The second texture coordinate has the radius in metres, negative on one side, and
/// how much the surfaces face outwards: 1 for a round wire, less than 0 for one seen from inside.
/// The tangent is the average of their normals, which is zero for a round wire.
pub const WIRE_SHADER: &str = "OpenTrainSimWire";

/// How the corners of the triangles are placed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Shape {
    Mesh,
    /// As modelled, but lit as if everything pointed up.
    Plant,
    /// All corners of a quad are at one point and the second texture coordinate moves them
    /// apart, always facing the camera. Lit as if pointing up.
    FacingCamera,
    /// As [`FacingCamera`](Self::FacingCamera), but only turning around the normal.
    AroundAxis,
    /// A wire, turned to the camera around its length: see [`WIRE_SHADER`].
    Wire,
}

/// Everything that needs its own pipeline.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct PipelineKey {
    pub look: Look,
    pub shape: Shape,
    pub blend: AlphaBlend,
    pub depth_write: bool,
    pub two_sided: bool,
    /// Whether pixels are dropped by their alpha. The GPU is faster where none can be.
    pub cut_out: bool,
    pub mark: Mark,
    /// Which pass of a named shader with more than one. The others are 0.
    pub pass: u8,
}

/// What a draw does with the mark that each pixel has for whether its surface is unlit. The
/// original blends decals into the surface's colour before it is lit, so they are as bright as
/// what they lie on: the text on a backlit screen does not darken with the cab.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Mark {
    Ignore,
    SetLit,
    SetUnlit,
    OnlyOnLit,
    OnlyOnUnlit,
}

/// When a draw happens. Each stage needs the ones before it to be finished.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Stage {
    Solid,
    /// Blended over the solid surface it lies on.
    Decal,
    /// From back to front.
    Sorted,
    /// Among the sorted ones, after the last that leaves its depth.
    Wire,
}

/// How mirror-like a surface is. The strengths are fixed in the original's shaders.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct Gloss {
    highlight: Strength,
    reflection: Strength,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct Strength {
    amount: f32,
    /// Multiplied by the alpha of the texture.
    masked: bool,
}

impl Strength {
    const NONE: Self = Self::even(0.0);

    const fn even(amount: f32) -> Self {
        Self {
            amount,
            masked: false,
        }
    }

    const fn masked(amount: f32) -> Self {
        Self {
            amount,
            masked: true,
        }
    }
}

/// How to draw a material.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Style<'a> {
    key: PipelineKey,
    stage: Stage,
    gloss: Gloss,
    /// For [`Look::Stages`].
    technique: Option<&'a Technique>,
}

/// `None` if the material is never visible. `named` are the game's named shaders.
fn style<'a>(material: &Material, named: &'a NamedShaders) -> Option<Style<'a>> {
    let shader = material.shader.to_ascii_lowercase();
    let mut key = PipelineKey {
        look: Look::Lit,
        shape: Shape::Mesh,
        blend: material.blend,
        depth_write: material.depth_write,
        two_sided: material.two_sided,
        cut_out: material.alpha_test.is_some(),
        mark: Mark::Ignore,
        pass: 0,
    };
    let mut stage = if key.blend == AlphaBlend::None {
        Stage::Solid
    } else {
        Stage::Sorted
    };
    let mut gloss = Gloss::default();
    let mut glossy = |look, highlight, reflection| {
        gloss = Gloss {
            highlight,
            reflection,
        };
        look
    };
    let (none, even, masked) = (Strength::NONE, Strength::even, Strength::masked);
    match shader.strip_suffix(".fx").unwrap_or(&shader) {
        _ if !material.visible => return None,
        // The last two are shapes for casting shadows.
        "invisible" | "stencilshadow" | "trainshadowonly" => return None,
        // Blended by how much of each pixel the wire covers.
        "opentrainsimwire" => {
            (key.look, key.shape) = (Look::Wire, Shape::Wire);
            key.two_sided = true;
            key.blend = AlphaBlend::Blend;
            key.depth_write = false;
            stage = Stage::Wire;
        }
        "trainlightmapwithdiffuse" => key.look = Look::LightMapped,
        "trainbumpspecenvmask" => key.look = glossy(Look::Bumped, masked(1.0), masked(0.3)),
        "trainbumpspecenv" => key.look = glossy(Look::Bumped, masked(1.0), even(0.3)),
        "trainbumpspecmask" => key.look = glossy(Look::Bumped, masked(1.0), none),
        "trainbumpspec" => key.look = glossy(Look::Bumped, even(1.0), none),
        "trainbumpenvmask" => key.look = glossy(Look::Bumped, none, masked(0.5)),
        "trainbumpenv" => key.look = glossy(Look::Bumped, none, even(0.5)),
        "trainspecenvmask" => key.look = glossy(Look::Glossy, masked(1.0), masked(0.2)),
        "trainspecenv" => key.look = glossy(Look::Glossy, even(1.0), even(0.2)),
        "trainenv" => key.look = glossy(Look::Glossy, none, even(0.2)),
        "trainflora" => key.shape = Shape::Plant,
        // These two do the same in the original too.
        "trainuprightviewfacingflora" | "trainviewfacingflora" => key.shape = Shape::FacingCamera,
        "prelitperpaxisviewspaceoffset" => {
            (key.look, key.shape) = (Look::Unlit, Shape::AroundAxis);
        }
        // The glow of a lamp. Whether it shows is up to the night-only node it sits in.
        "prelitviewspaceoffset" => (key.look, key.shape) = (Look::Unlit, Shape::FacingCamera),
        // The rest of the `.fx` shaders here blend whatever the material says.
        "trainglass" => {
            key.look = glossy(Look::Glass, even(1.0), none);
            key.blend = AlphaBlend::Blend;
            key.depth_write = false;
            key.two_sided = false;
            stage = Stage::Sorted;
        }
        // Rain is not drawn yet. Without it, this is plain glass that does not reflect.
        "trainglassweathereffects" => {
            key.blend = AlphaBlend::Blend;
            key.depth_write = false;
            stage = Stage::Sorted;
        }
        "traindecal" => {
            key.blend = AlphaBlend::Blend;
            stage = Stage::Decal;
        }
        name if name.starts_with("unlit")
            || name.starts_with("prelit")
            || name.ends_with("unlit") =>
        {
            key.look = Look::Unlit;
        }
        // Plain lighting is also the fallback, so that no model is invisible.
        _ => {}
    }
    // The game draws the older materials that it does not replace by their named shader: the
    // blended ones, which are under a Z sorter (spec: formats/shaders.md). The shape stays as above.
    let technique = named
        .get(&material.shader)
        .and_then(|shader| shader.technique())
        .filter(|_| material.blend != AlphaBlend::None && !shader.ends_with(".fx"));
    if technique.is_some() {
        key.look = Look::Stages;
    }
    Some(Style {
        key,
        stage,
        gloss,
        technique,
    })
}

/// The extra draws for the later passes of a named shader. They come after everything solid,
/// and after the first pass, which has the same sort point.
fn later_pass_keys(key: PipelineKey, technique: Option<&Technique>) -> Vec<PipelineKey> {
    technique.map_or_else(Vec::new, |technique| {
        later_passes(technique)
            .into_iter()
            .map(|(pass, blend)| PipelineKey {
                pass,
                blend,
                depth_write: false,
                mark: Mark::Ignore,
                ..key
            })
            .collect()
    })
}

/// The pipelines a draw needs, now that it is known in which stage it is.
fn passes(key: PipelineKey, stage: Stage) -> Vec<PipelineKey> {
    let with = |look, mark| PipelineKey { look, mark, ..key };
    match stage {
        Stage::Solid if key.look == Look::Unlit => vec![with(key.look, Mark::SetUnlit)],
        Stage::Solid => vec![with(key.look, Mark::SetLit)],
        // Only one of them shows in each pixel.
        Stage::Decal => vec![
            with(key.look, Mark::OnlyOnLit),
            with(Look::UnlitDecal, Mark::OnlyOnUnlit),
        ],
        Stage::Sorted | Stage::Wire => vec![key],
    }
}

fn material_uniform(material: &Material, style: &Style) -> MaterialUniform {
    let gloss = style.gloss;
    let mask = |strength: Strength| if strength.masked { 1.0 } else { 0.0 };
    // Stages move their own coordinates.
    let scrolls =
        material.shader.to_ascii_lowercase().contains("uvoffset") && style.technique.is_none();
    MaterialUniform {
        specular_power: material.specular_power * gloss.highlight.amount,
        specular_exponent: material.custom[0],
        reflection: gloss.reflection.amount,
        alpha_test: material
            .alpha_test
            .map_or(-1.0, |reference| f32::from(reference) / 255.0),
        highlight_mask: mask(gloss.highlight),
        reflection_mask: mask(gloss.reflection),
        scroll: if scrolls { material.scroll } else { [0.0; 2] },
        stages: style
            .technique
            .map(|technique| StageProgram::new(technique, material.scroll))
            .unwrap_or_default(),
    }
}

/// A material on the GPU.
pub(crate) struct GpuMaterial {
    /// One for each texture it shows in turn. Never empty.
    frames: Vec<wgpu::BindGroup>,
    frames_per_second: f32,
}

impl GpuMaterial {
    /// `time` is in seconds.
    pub fn at(&self, time: f64) -> &wgpu::BindGroup {
        &self.frames[frame_at(time, self.frames_per_second, self.frames.len())]
    }
}

/// Which of `count` frames to show.
fn frame_at(time: f64, per_second: f32, count: usize) -> usize {
    (time * f64::from(per_second)).rem_euclid(count as f64) as usize % count
}

pub(crate) struct GpuDraw {
    pub key: PipelineKey,
    pub stage: Stage,
    pub material: usize,
    pub node: Option<usize>,
    pub base_vertex: i32,
    pub first_index: u32,
    pub index_count: u32,
    lod: Vec<Lod>,
    /// In the model's space.
    sort_point: Vec3,
    /// A sphere around it in its node's space.
    centre: Vec3,
    radius: f32,
    /// How far the shader can move a corner from there, in metres.
    spread: f32,
}

/// Limits to the distance at which something shows.
struct Lod {
    /// In the model's space.
    point: Vec3,
    further_than: f32,
    nearer_than: f32,
}

/// A model on the GPU, to be drawn any number of times.
pub struct GpuModel {
    pub(crate) vertices: wgpu::Buffer,
    pub(crate) indices: wgpu::Buffer,
    /// `None` where nothing is ever drawn.
    pub(crate) materials: Vec<Option<GpuMaterial>>,
    pub(crate) draws: Vec<GpuDraw>,
    nodes: Vec<Node>,
    /// Around everything, in the model's space.
    centre: Vec3,
    radius: f32,
    /// Nothing shows further away than this.
    visible_to: f32,
    /// Kept so that it is known which textures are in use.
    _textures: Vec<GpuTexture>,
}

struct Node {
    name: String,
    /// From the node to the model.
    to_model: Mat4,
    /// From the node to its parent, as the model file has it.
    rest: Mat4,
    parent: Option<usize>,
    visible: bool,
    /// `Some(true)` for a node (or a child of one) that only shows at night, `Some(false)` for
    /// one that only shows by day.
    only_at_night: Option<bool>,
}

/// Where the nodes of one copy of a model are. Copies that are not posed use the model's own.
#[derive(Debug, Clone, PartialEq)]
pub struct NodePose {
    /// From the node to its parent.
    local: Vec<Mat4>,
    visible: Vec<bool>,
    /// From the node to the model.
    to_model: Vec<Mat4>,
    /// Nothing of this copy is drawn; what its nodes show is kept for when it is again.
    off: bool,
}

impl NodePose {
    pub fn set_off(&mut self, off: bool) {
        self.off = off;
    }
}

impl GpuModel {
    /// No point of the model at rest is further than this from its origin.
    pub fn reach(&self) -> f32 {
        self.centre.length() + self.radius
    }

    /// Uploads a model. `load_texture` gets each texture name once; where it has no answer, a
    /// plain grey, a flat normal map or a light map without shade is used.
    pub fn new(
        uploader: &Uploader,
        model: &Model,
        mut load_texture: impl FnMut(&str) -> Option<GpuTexture>,
    ) -> Self {
        let mut vertices = Vec::new();
        let mut buffer_starts = Vec::new();
        for buffer in &model.vertex_buffers {
            buffer_starts.push(vertices.len() as u32);
            vertices.extend(buffer.vertices.iter().map(|v| GpuVertex {
                position: v.position,
                normal: v.normal,
                uv: [v.uv[0], v.uv[1]],
                tangent: v.tangent,
                colour: v.colour,
                more_uv: [v.uv[2], v.uv[3]],
            }));
        }

        let named = uploader.named_shaders();
        let styles: Vec<_> = model
            .materials
            .iter()
            .map(|material| style(material, named))
            .collect();
        let mut textures = HashMap::new();
        let mut texture = |name: Option<&String>, fallback: &GpuTexture| {
            let Some(name) = name else {
                return fallback.clone();
            };
            textures
                .entry(name.to_lowercase())
                .or_insert_with(|| load_texture(name))
                .clone()
                .unwrap_or_else(|| fallback.clone())
        };
        let materials = model
            .materials
            .iter()
            .zip(&styles)
            .map(|(material, style)| {
                let Some(style) = style else {
                    // Nothing draws with it, so its textures are not worth loading.
                    return None;
                };
                let mut others: [GpuTexture; MAX_TEXTURES - 1] =
                    std::array::from_fn(|_| uploader.white.clone());
                match (style.key.look, style.technique) {
                    (Look::Bumped, _) => {
                        others[0] = texture(material.textures.get(1), &uploader.flat_normal);
                    }
                    (Look::LightMapped, _) => {
                        others[0] = texture(material.textures.get(1), &uploader.white);
                    }
                    (Look::Stages, Some(technique)) => {
                        let used = textures_used(technique);
                        for (slot, other) in others.iter_mut().enumerate() {
                            if used[slot + 1] {
                                *other = texture(material.textures.get(slot + 1), &uploader.white);
                            }
                        }
                    }
                    _ => {}
                }
                let uniform = material_uniform(material, style);
                let (frames_per_second, names) = match &material.frames {
                    Some(frames) => (
                        frames.per_second,
                        frames.textures.iter().map(Some).collect(),
                    ),
                    None => (0.0, vec![material.textures.first()]),
                };
                let frames = names
                    .into_iter()
                    .map(|name| {
                        let first = texture(name, &uploader.grey);
                        let [second, third, fourth] = &others;
                        uploader.material_bind_group(
                            bytemuck::bytes_of(&uniform),
                            [&first, second, third, fourth],
                        )
                    })
                    .collect();
                Some(GpuMaterial {
                    frames,
                    frames_per_second,
                })
            })
            .collect();

        let nodes = nodes(model);
        let in_model = |point: [f32; 3], node: Option<usize>| {
            let point = Vec3::from(point);
            node.map_or(point, |node| nodes[node].to_model.transform_point3(point))
        };
        let draws: Vec<_> = model
            .draws
            .iter()
            .filter_map(|draw| Some((draw, styles[draw.material]?)))
            .flat_map(|(draw, style)| {
                // The model can ask for sorting where the material does not blend.
                let stage = if draw.sort.is_some() {
                    Stage::Sorted
                } else {
                    style.stage
                };
                let later = later_pass_keys(style.key, style.technique)
                    .into_iter()
                    .map(move |key| (draw, key, Stage::Sorted));
                passes(style.key, stage)
                    .into_iter()
                    .map(move |key| (draw, key, stage))
                    .chain(later)
            })
            .map(|(draw, key, stage)| {
                let (centre, radius, spread) = draw_bounds(model, draw, key.shape);
                GpuDraw {
                    key,
                    centre,
                    radius,
                    spread,
                    stage,
                    material: draw.material,
                    node: draw.transform,
                    base_vertex: (buffer_starts[draw.vertex_buffer] + draw.base_vertex) as i32,
                    first_index: draw.first_index,
                    index_count: draw.index_count,
                    lod: draw
                        .lod
                        .iter()
                        .map(|range| Lod {
                            point: in_model(range.point, range.transform),
                            further_than: range.further_than.unwrap_or(-1.0),
                            nearer_than: range.nearer_than,
                        })
                        .collect(),
                    sort_point: draw.sort.map_or_else(
                        || in_model([0.0; 3], draw.transform),
                        |sort| in_model(sort.point, sort.transform),
                    ),
                }
            })
            .collect();

        let (centre, radius) = bounds(model, &nodes);
        let visible_to = draws.iter().map(GpuDraw::visible_to).fold(0.0, f32::max);
        let buffer = |label, contents, usage| {
            uploader
                .device()
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some(label),
                    contents,
                    usage,
                })
        };
        Self {
            vertices: buffer(
                "vertices",
                bytemuck::cast_slice(&vertices),
                wgpu::BufferUsages::VERTEX,
            ),
            indices: buffer(
                "indices",
                bytemuck::cast_slice(&model.indices),
                wgpu::BufferUsages::INDEX,
            ),
            materials,
            draws,
            nodes,
            centre,
            radius,
            visible_to,
            _textures: textures.into_values().flatten().collect(),
        }
    }

    /// Shows or hides a node and everything below it. Returns whether there is such a node.
    pub fn set_visible(&mut self, name: &str, visible: bool) -> bool {
        let mut found = false;
        for node in self
            .nodes
            .iter_mut()
            .filter(|n| n.name.eq_ignore_ascii_case(name))
        {
            node.visible = visible;
            found = true;
        }
        found
    }

    /// Where every node is and which show, for a copy of this model: the model's own, until
    /// [`pose_node`](Self::pose_node) and [`show_node`](Self::show_node) change it.
    pub fn rest_pose(&self) -> NodePose {
        NodePose {
            local: self.nodes.iter().map(|n| n.rest).collect(),
            visible: self.nodes.iter().map(|n| n.visible).collect(),
            to_model: self.nodes.iter().map(|n| n.to_model).collect(),
            off: false,
        }
    }

    /// `pose`, which was of `old`, for this model: the same file read with other text on it. Only
    /// nodes that differ at rest (the digits for the text's length) take this model's visibility;
    /// what was posed, shown or hidden since stays.
    pub fn take_pose(&self, old: &GpuModel, mut pose: NodePose) -> NodePose {
        for ((visible, node), before) in pose.visible.iter_mut().zip(&self.nodes).zip(&old.nodes) {
            if node.visible != before.visible {
                *visible = node.visible;
            }
        }
        pose
    }

    /// Moves the nodes called `name` in `pose`, as animations do: where `translation` or
    /// `rotation` is given it replaces the one the model file has. `scale` replaces the scale.
    /// Returns whether there is such a node. Call [`solve`](Self::solve) once all are set.
    pub fn pose_node(
        &self,
        pose: &mut NodePose,
        name: &str,
        translation: Option<Vec3>,
        rotation: Option<Quat>,
        scale: Option<Vec3>,
    ) -> bool {
        let mut found = false;
        for (index, node) in self.matching(name) {
            let (rest_scale, turn, shift) = node.rest.to_scale_rotation_translation();
            pose.local[index] = Mat4::from_scale_rotation_translation(
                scale.unwrap_or(rest_scale),
                rotation.unwrap_or(turn),
                translation.unwrap_or(shift),
            );
            found = true;
        }
        found
    }

    /// Turns the nodes called `name` by `angle` radians about their own X axis from where the
    /// model has them at rest: a wheel's spin.
    pub fn spin_node(&self, pose: &mut NodePose, name: &str, angle: f32) -> bool {
        let mut found = false;
        for (index, node) in self.matching(name) {
            let (scale, turn, shift) = node.rest.to_scale_rotation_translation();
            pose.local[index] = Mat4::from_scale_rotation_translation(
                scale,
                turn * Quat::from_rotation_x(angle),
                shift,
            );
            found = true;
        }
        found
    }

    /// Shows or hides the nodes called `name` in `pose`. Only their own meshes: the game keeps a
    /// flag for each node and hides nothing below it (the AP Class 365's unlit DRA button is a
    /// child of the lit one).
    pub fn show_node(&self, pose: &mut NodePose, name: &str, visible: bool) -> bool {
        let mut found = false;
        for (index, _) in self.matching(name) {
            pose.visible[index] = visible;
            found = true;
        }
        found
    }

    /// Shows or hides every node of `pose`.
    pub fn show_all(&self, pose: &mut NodePose, visible: bool) {
        pose.visible.fill(visible);
    }

    /// Works out where each node of `pose` is after the changes.
    pub fn solve(&self, pose: &mut NodePose) {
        for index in 0..self.nodes.len() {
            let mut to_model = pose.local[index];
            let mut parent = self.nodes[index].parent;
            while let Some(above) = parent {
                to_model = pose.local[above] * to_model;
                parent = self.nodes[above].parent;
            }
            pose.to_model[index] = to_model;
        }
    }

    /// The first node with this name.
    pub fn find_node(&self, name: &str) -> Option<usize> {
        self.matching(name).next().map(|(index, _)| index)
    }

    /// Whether the model has a node with this name.
    pub fn has_node(&self, name: &str) -> bool {
        self.matching(name).next().is_some()
    }

    /// The size of the model's own node list, which a pose must match.
    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    fn matching<'a>(&'a self, name: &'a str) -> impl Iterator<Item = (usize, &'a Node)> {
        self.nodes
            .iter()
            .enumerate()
            .filter(move |(_, n)| n.name.eq_ignore_ascii_case(name))
    }

    /// Whether `pose` has the node shown, by day or by night.
    pub fn shows_node(&self, node: Option<usize>, pose: Option<&NodePose>) -> bool {
        self.is_visible(node, pose, false) || self.is_visible(node, pose, true)
    }

    fn is_visible(&self, node: Option<usize>, pose: Option<&NodePose>, night: bool) -> bool {
        node.is_none_or(|index| {
            pose.map_or(self.nodes[index].visible, |pose| {
                !pose.off && pose.visible[index]
            }) && self.nodes[index]
                .only_at_night
                .is_none_or(|only| only == night)
        })
    }

    /// How near a copy of the model comes to the camera, and the matrix from it to the space
    /// around the camera. `None` if the copy cannot be seen.
    pub(crate) fn place(&self, placement: &Placement, view: &View) -> Option<(f32, Mat4)> {
        let axes = placement.axes;
        let offset = (placement.position - view.eye).as_vec3();
        let stretch = axes.x_axis.length_squared();
        let stretch = stretch.max(axes.y_axis.length_squared());
        let stretch = stretch.max(axes.z_axis.length_squared()).sqrt();
        let (centre, radius) = (offset + axes * self.centre, self.radius * stretch);
        // The points that distances are measured from can be anywhere in the model.
        let reach = self.visible_to + 2.0 * radius;
        (centre.length_squared() <= reach * reach && view.sees(centre, radius)).then(|| {
            let matrix = Mat4::from_mat3_translation(axes, offset);
            (centre.length() - radius, matrix)
        })
    }

    pub fn node_matrix(&self, node: Option<usize>, pose: Option<&NodePose>) -> Mat4 {
        node.map_or(Mat4::IDENTITY, |node| {
            pose.map_or(self.nodes[node].to_model, |pose| pose.to_model[node])
        })
    }

    /// `place` is a matrix from [`place`](Self::place).
    pub(crate) fn shows(
        &self,
        draw: &GpuDraw,
        place: &Mat4,
        pose: Option<&NodePose>,
        night: bool,
    ) -> bool {
        self.is_visible(draw.node, pose, night)
            && draw.lod.iter().all(|range| {
                let distance = place.transform_point3(range.point).length();
                distance <= range.nearer_than && distance > range.further_than
            })
    }

    /// Distance from the camera, for sorting.
    pub(crate) fn sort_distance(&self, draw: &GpuDraw, place: &Mat4) -> f32 {
        place.transform_point3(draw.sort_point).length()
    }
}

impl GpuDraw {
    /// The centre and radius of a sphere around it. `matrix` is from its node to the space around
    /// the camera.
    pub(crate) fn sphere(&self, matrix: &Mat4) -> (Vec3, f32) {
        let axes = [matrix.x_axis, matrix.y_axis, matrix.z_axis].map(|axis| axis.truncate());
        // The longest axis if they are at right angles, and never too little if they are not.
        let stretch = axes
            .map(|axis| axes.iter().map(|other| axis.dot(*other).abs()).sum())
            .into_iter()
            .fold(0.0, f32::max);
        let radius = self.radius * stretch.sqrt() + self.spread;
        (matrix.transform_point3(self.centre), radius)
    }

    fn visible_to(&self) -> f32 {
        let limits = self.lod.iter().map(|range| range.nearer_than);
        limits.fold(f32::INFINITY, f32::min)
    }
}

/// The centre and radius of a sphere around the vertices of a draw, and how far its shader can
/// move them.
fn draw_bounds(model: &Model, draw: &assets::Draw, shape: Shape) -> (Vec3, f32, f32) {
    let vertices = &model.vertex_buffers[draw.vertex_buffer].vertices;
    let range = draw.first_index as usize..(draw.first_index + draw.index_count) as usize;
    let used = || {
        let indices = model.indices[range.clone()].iter();
        indices.map(|&index| &vertices[(draw.base_vertex + index) as usize])
    };
    let (mut min, mut max, mut spread) = (Vec3::INFINITY, Vec3::NEG_INFINITY, 0.0_f32);
    for vertex in used() {
        let point = Vec3::from(vertex.position);
        (min, max) = (min.min(point), max.max(point));
        match shape {
            Shape::FacingCamera | Shape::AroundAxis => {
                spread = spread.max(Vec2::from(vertex.uv[1]).length());
            }
            Shape::Wire => spread = spread.max(vertex.uv[1][0].abs()),
            Shape::Mesh | Shape::Plant => {}
        }
    }
    if min.x > max.x {
        return (Vec3::ZERO, 0.0, 0.0);
    }
    let centre = (min + max) / 2.0;
    let radius = used()
        .map(|vertex| centre.distance(Vec3::from(vertex.position)))
        .fold(0.0, f32::max);
    (centre, radius, spread)
}

/// The centre and radius of a sphere around all vertices.
fn bounds(model: &Model, nodes: &[Node]) -> (Vec3, f32) {
    let (mut min, mut max) = (Vec3::INFINITY, Vec3::NEG_INFINITY);
    for draw in &model.draws {
        let vertices = &model.vertex_buffers[draw.vertex_buffer].vertices;
        let range = draw.first_index as usize..(draw.first_index + draw.index_count) as usize;
        for &index in &model.indices[range] {
            let vertex = &vertices[(draw.base_vertex + index) as usize];
            let mut point = Vec3::from(vertex.position);
            if let Some(node) = draw.transform {
                point = nodes[node].to_model.transform_point3(point);
            }
            // Shaders that face the camera move corners by the second texture coordinate.
            // For others it is small, so this only makes the sphere a little large.
            let spread = vertex.uv[1].map(f32::abs).iter().sum::<f32>();
            let spread = Vec3::splat(if spread < 100.0 { spread } else { 0.0 });
            min = min.min(point - spread);
            max = max.max(point + spread);
        }
    }
    if min.x > max.x {
        return (Vec3::ZERO, 0.0);
    }
    ((min + max) / 2.0, (max - min).length() / 2.0)
}

fn nodes(model: &Model) -> Vec<Node> {
    let mut nodes: Vec<Node> = model
        .transforms
        .iter()
        .map(|transform| {
            let mut to_model = Mat4::from_cols_array(&transform.local);
            let mut parent = transform.parent;
            while let Some(index) = parent {
                let above = &model.transforms[index];
                to_model = Mat4::from_cols_array(&above.local) * to_model;
                parent = above.parent;
            }
            Node {
                name: transform.name.clone(),
                to_model,
                rest: Mat4::from_cols_array(&transform.local),
                parent: transform.parent,
                visible: true,
                only_at_night: None,
            }
        })
        .collect();
    // Like the original, only the last node of each kind is switched with the time of day.
    let last = |matches: fn(&str) -> bool| nodes.iter().rposition(|n| matches(&n.name));
    let (night, day) = (last(is_night_name), last(is_day_name));
    for index in 0..nodes.len() {
        let mut node = Some(index);
        while let Some(at) = node {
            if Some(at) == night {
                nodes[index].only_at_night = Some(true);
            } else if Some(at) == day {
                nodes[index].only_at_night = Some(false);
            }
            node = nodes[at].parent;
        }
    }
    nodes
}

/// Whether a node is for the night: its name ends in `_night` or has `night` in it.
fn is_night_name(name: &str) -> bool {
    name.to_ascii_lowercase().contains("night")
}

/// Whether a node is for the day: its name ends in `_day`.
fn is_day_name(name: &str) -> bool {
    name.to_ascii_lowercase().ends_with("_day")
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_sphere_of_a_draw_moves_and_grows_with_its_node() {
        let draw = GpuDraw {
            key: style(&material("TrainBasicObjectDiffuse.fx"), &NONE)
                .unwrap()
                .key,
            stage: Stage::Solid,
            material: 0,
            node: None,
            base_vertex: 0,
            first_index: 0,
            index_count: 0,
            lod: Vec::new(),
            sort_point: Vec3::ZERO,
            centre: Vec3::X,
            radius: 2.0,
            spread: 0.5,
        };
        let moved = Mat4::from_translation(Vec3::Y);
        let (centre, radius) = draw.sphere(&moved);
        assert!(centre.distance(Vec3::new(1.0, 1.0, 0.0)) < 1e-5 && (radius - 2.5).abs() < 1e-5);
        let (_, radius) = draw.sphere(&(moved * Mat4::from_scale(Vec3::new(1.0, 3.0, 1.0))));
        assert!((radius - 6.5).abs() < 1e-5);
        // A sheared node stretches more than its longest axis.
        let sheared = Mat4::from_cols(
            Vec3::X.extend(0.0),
            Vec3::new(1.0, 1.0, 0.0).extend(0.0),
            Vec3::Z.extend(0.0),
            Vec3::ZERO.extend(1.0),
        );
        let farthest = sheared.transform_vector3(Vec3::new(1.0, 1.0, 0.0).normalize() * 2.0);
        assert!(draw.sphere(&sheared).1 >= farthest.length() + 0.5);
    }

    #[test]
    fn day_and_night_names() {
        assert!(super::is_night_name("Lamp_Night"));
        assert!(super::is_night_name("nightglow"));
        assert!(super::is_day_name("Windows_day"));
        assert!(!super::is_day_name("day_windows"));
    }

    use super::*;

    static NONE: std::sync::LazyLock<NamedShaders> =
        std::sync::LazyLock::new(NamedShaders::default);

    fn material(shader: &str) -> Material {
        Material {
            name: String::new(),
            shader: shader.to_owned(),
            textures: vec![],
            blend: AlphaBlend::None,
            alpha_test: None,
            two_sided: true,
            depth_write: true,
            visible: true,
            specular_power: 0.5,
            custom: [64.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            scroll: [0.5, -0.05],
            frames: None,
        }
    }

    #[test]
    fn shaders_have_the_looks_in_the_spec() {
        let drawn =
            |shader| style(&material(shader), &NONE).map(|s| (s.key.look, s.key.shape, s.stage));
        let cases = [
            (
                "TrainLightMapWithDiffuse.fx",
                Look::LightMapped,
                Shape::Mesh,
                Stage::Solid,
            ),
            (
                "TrainUprightViewFacingFlora.fx",
                Look::Lit,
                Shape::FacingCamera,
                Stage::Solid,
            ),
            ("TrainFlora.fx", Look::Lit, Shape::Plant, Stage::Solid),
            (
                "PrelitViewSpaceOffset",
                Look::Unlit,
                Shape::FacingCamera,
                Stage::Solid,
            ),
            (
                "PrelitPerpAxisViewSpaceOffset",
                Look::Unlit,
                Shape::AroundAxis,
                Stage::Solid,
            ),
            (
                "UnlitSingleUVOffset",
                Look::Unlit,
                Shape::Mesh,
                Stage::Solid,
            ),
            ("TrainGlass.fx", Look::Glass, Shape::Mesh, Stage::Sorted),
            ("NoSuchShader.fx", Look::Lit, Shape::Mesh, Stage::Solid),
        ];
        for (shader, look, shape, stage) in cases {
            assert_eq!(drawn(shader), Some((look, shape, stage)), "{shader}");
        }
        for shader in ["StencilShadow.fx", "TrainShadowOnly.fx", "Invisible"] {
            assert_eq!(drawn(shader), None, "{shader}");
        }
    }

    #[test]
    fn decals_are_as_bright_as_what_they_lie_on() {
        let marks = |shader| {
            let Style { key, stage, .. } = style(&material(shader), &NONE).unwrap();
            let passes = passes(key, stage).into_iter();
            passes.map(|k| (k.look, k.mark)).collect::<Vec<_>>()
        };
        assert_eq!(marks("UnlitSingle"), [(Look::Unlit, Mark::SetUnlit)]);
        assert_eq!(marks("Lit3DirSingle"), [(Look::Lit, Mark::SetLit)]);
        let both = [
            (Look::Lit, Mark::OnlyOnLit),
            (Look::UnlitDecal, Mark::OnlyOnUnlit),
        ];
        assert_eq!(marks("TrainDecal.fx"), both);
        assert_eq!(marks("TrainGlass.fx"), [(Look::Glass, Mark::Ignore)]);
    }

    #[test]
    fn masks_and_strengths_depend_on_the_shader() {
        let uniform = |shader| {
            let material = material(shader);
            let u = material_uniform(&material, &style(&material, &NONE).unwrap());
            [
                u.specular_power,
                u.highlight_mask,
                u.reflection,
                u.reflection_mask,
            ]
        };
        assert_eq!(uniform("TrainBumpSpecEnvMask.fx"), [0.5, 1.0, 0.3, 1.0]);
        assert_eq!(uniform("TrainBumpSpec.fx"), [0.5, 0.0, 0.0, 0.0]);
        assert_eq!(uniform("TrainEnv.fx"), [0.0, 0.0, 0.2, 0.0]);
        assert_eq!(uniform("TrainGlass.fx")[0], 0.5);
    }

    #[test]
    fn only_offset_shaders_scroll() {
        let scroll = |shader| {
            let material = material(shader);
            material_uniform(&material, &style(&material, &NONE).unwrap()).scroll
        };
        assert_eq!(scroll("Lit3DirSingleUVOffset"), [0.5, -0.05]);
        assert_eq!(scroll("PrelitViewSpaceOffset"), [0.0, 0.0]);
    }

    /// Two of the game's named shaders, as its file has them.
    fn named() -> NamedShaders {
        let stage = r#"<RenderStage UVChannel="0" TextureIndex="0"><D3DTextureStageVars ColorOp="2" ColorArg1="2"/></RenderStage>"#;
        NamedShaders::parse(&format!(
            r#"<ShaderFile><schema><defElement name="D3DTextureStageVars">
            <attribute name="ColorOp" default="4" ext:textureStageStatePC="1" />
            <attribute name="ColorArg1" default="0" ext:textureStageStatePC="2" />
            <attribute name="TextureTransformFlags" default="0" ext:textureStageStatePC="24" />
            </defElement></schema>
            <Shader Name="PrelitDualAdd"><PlatformShader Platform="PC"><Technique>
            <RenderPass>{stage}</RenderPass><RenderPass AlphaOp="ADD">{stage}</RenderPass>
            </Technique></PlatformShader></Shader>
            <Shader Name="PrelitViewSpaceOffset"><PlatformShader Platform="PC"><Technique>
            <RenderPass>{stage}</RenderPass></Technique></PlatformShader></Shader>
            </ShaderFile>"#
        ))
        .unwrap()
    }

    #[test]
    fn blended_older_materials_use_their_named_shader() {
        let named = named();
        let blended = |shader| Material {
            blend: AlphaBlend::Blend,
            ..material(shader)
        };
        let glow = style(&blended("PrelitViewSpaceOffset"), &named).unwrap();
        // The shape still comes from the name.
        assert_eq!(
            (glow.key.look, glow.key.shape),
            (Look::Stages, Shape::FacingCamera)
        );
        assert_eq!(later_pass_keys(glow.key, glow.technique), []);
        // Solid ones are replaced by the game, and drawn by name here.
        let solid = style(&material("PrelitViewSpaceOffset"), &named).unwrap();
        assert_eq!(solid.key.look, Look::Unlit);
        assert!(solid.technique.is_none());
        let added = style(&blended("prelitdualadd"), &named).unwrap();
        let later = later_pass_keys(added.key, added.technique);
        assert_eq!(later.len(), 1);
        assert_eq!((later[0].pass, later[0].blend), (1, AlphaBlend::Add));
        assert!(!later[0].depth_write);
        let uniform = material_uniform(&blended("PrelitDualAdd"), &added);
        // The stages move the texture, not the vertex shader.
        assert_eq!(uniform.scroll, [0.0; 2]);
        assert_eq!(uniform.stages.scroll, [0.5, -0.05]);
        assert_eq!(uniform.stages.count, 2);
        // Names of `.fx` effects are never named shaders.
        assert_eq!(
            style(&blended("PrelitDualAdd.fx"), &named)
                .unwrap()
                .key
                .look,
            Look::Unlit
        );
    }

    #[test]
    fn frames_repeat() {
        let shown = |time| frame_at(time, 9.0, 18);
        assert_eq!([0.0, 0.1, 0.12, 1.95, 2.0].map(shown), [0, 0, 1, 17, 0]);
        assert_eq!(frame_at(5.0, 0.0, 1), 0);
        assert_eq!(frame_at(5.0, f32::NAN, 3), 0);
    }
}

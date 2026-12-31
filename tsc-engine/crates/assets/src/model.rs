//! Reads a model (`.GeoPcDx`): its vertices, materials and nodes (spec: `formats/geopcdx.md`).

use std::borrow::Cow;
use std::collections::HashMap;

use serz::Element;

use crate::Error;
use crate::crypt::{Rc4, model_stream};
use crate::tree::{
    Ids, blob, boolean, count, elements, field, float, floats, integer, list, string, text, value,
    values,
};

mod skin;
#[cfg(test)]
mod tests;

use skin::Skins;

/// A model, with its scene graph flattened into a list of draws.
///
/// Space: metres, X right, Y up, Z forward (left-handed). Seen from the front, the
/// corners of a triangle run anticlockwise.
#[derive(Debug, Clone, PartialEq)]
pub struct Model {
    pub materials: Vec<Material>,
    pub transforms: Vec<Transform>,
    pub vertex_buffers: Vec<VertexBuffer>,
    /// Triangle lists; strips are unrolled on loading.
    pub indices: Vec<u32>,
    pub draws: Vec<Draw>,
    pub min: [f32; 3],
    pub max: [f32; 3],
}

/// A named node that animations and scripts can move.
#[derive(Debug, Clone, PartialEq)]
pub struct Transform {
    pub name: String,
    /// Index in the same list. Parents never form a loop.
    pub parent: Option<usize>,
    /// Local to parent. Row vectors with the translation last, which is the same memory
    /// order as column vectors stored by column.
    pub local: [f32; 16],
}

#[derive(Debug, Clone, PartialEq)]
pub struct VertexBuffer {
    pub vertices: Vec<Vertex>,
    /// What moves each vertex, in the same order. Empty unless the mesh is skinned.
    pub skin: Vec<Influence>,
}

/// The bones that move a vertex of a skinned mesh, and how much of each.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Influence {
    /// Places in [`Draw::bones`].
    pub bones: [u8; 4],
    /// 0 for those not used; together 1.
    pub weights: [f32; 4],
}

/// How many texture coordinate sets a [`Vertex`] keeps: as many as the named shaders use. (The
/// field is written with the number, as the constant there trips a compiler bug in 1.95.)
pub const UV_SETS: usize = 4;

/// Parts a file leaves out are 0, except `colour`, which is white.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    /// The texture coordinate sets that shaders can use.
    pub uv: [[f32; 2]; 4],
    pub tangent: [f32; 3],
    /// Red, green, blue, alpha.
    pub colour: [u8; 4],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AlphaBlend {
    None,
    Blend,
    Add,
    Subtract,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Material {
    pub name: String,
    /// As written in the file, such as `TrainGlass.fx`.
    pub shader: String,
    /// Names for [`resolve_texture`](crate::resolve_texture).
    pub textures: Vec<String>,
    pub blend: AlphaBlend,
    /// Draw only pixels whose alpha (0–255) is above this.
    pub alpha_test: Option<u8>,
    pub two_sided: bool,
    pub depth_write: bool,
    pub visible: bool,
    pub specular_power: f32,
    /// `CUSTOMPARAM0` to `5`. The meaning depends on the shader.
    pub custom: [f32; 6],
    /// How far the texture moves across the surface each second, in texture widths and
    /// heights. Only the `UVOffset` shaders use it.
    pub scroll: [f32; 2],
    /// Replaces the first texture with a series of them.
    pub frames: Option<TextureFrames>,
    /// Of the older class for materials that change, even if this one does not.
    pub animated: bool,
}

/// Textures shown one after another, again and again.
#[derive(Debug, Clone, PartialEq)]
pub struct TextureFrames {
    pub per_second: f32,
    /// Never empty. Names as in [`Material::textures`].
    pub textures: Vec<String>,
}

/// Triangles that share a material and a transform.
#[derive(Debug, Clone, PartialEq)]
pub struct Draw {
    pub material: usize,
    /// For a skinned mesh, the one that puts it where it is at rest.
    pub transform: Option<usize>,
    /// The transforms that move the vertices of a skinned mesh, each from the mesh's own space to
    /// the model, as [`Influence`] numbers them; `None` leaves them as they are. Empty for others.
    pub bones: Vec<Option<usize>>,
    pub vertex_buffer: usize,
    /// Added to every index.
    pub base_vertex: u32,
    pub first_index: u32,
    pub index_count: u32,
    /// The draw is visible only if every range allows it.
    pub lod: Vec<LodRange>,
    /// Set if the draw has to be sorted from back to front.
    pub sort: Option<SortPoint>,
    /// Whether rays hit it, such as that of the mouse in a cab.
    pub collidable: bool,
}

/// Visible while `nearer_than >= distance > further_than`, measured from `point`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LodRange {
    pub point: [f32; 3],
    pub transform: Option<usize>,
    /// `None` for the closest level.
    pub further_than: Option<f32>,
    pub nearer_than: f32,
    /// Whether this is the last, coarsest level with a distance.
    pub coarsest: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SortPoint {
    pub point: [f32; 3],
    pub transform: Option<usize>,
}

/// Reads a `.GeoPcDx` file.
pub fn read_model(bytes: &[u8]) -> Result<Model, Error> {
    read_model_with_key(bytes, None)
}

/// Reads a `.GeoPcDx` file that may belong to a pack with an `EncryptionKey`
/// (see [`read_pack_key`](crate::read_pack_key)).
///
/// Not every model of such a pack is scrambled, and the file does not say which are. The model
/// is read as it is first, and only if that fails with the key.
pub fn read_model_with_key(bytes: &[u8], key: Option<&[u8]>) -> Result<Model, Error> {
    let document = serz::read(bytes)?.ok_or(Error::Empty)?;
    match (from_root(&document.root, None), key) {
        (Err(_), Some(key)) => from_root(&document.root, Some(key)),
        (result, _) => result,
    }
}

/// Hands out the blobs of a file in the order they are scrambled in.
struct Blobs(Option<Rc4>);

impl Blobs {
    fn next<'a>(
        &mut self,
        element: &'a Element,
        what: &'static str,
    ) -> Result<Cow<'a, [u8]>, Error> {
        let data = blob(element).ok_or(Error::Missing(what))?;
        Ok(match &mut self.0 {
            Some(stream) => {
                let mut copy = data.to_vec();
                stream.apply(&mut copy);
                Cow::Owned(copy)
            }
            None => Cow::Borrowed(data),
        })
    }
}

fn from_root(root: &Element, key: Option<&[u8]>) -> Result<Model, Error> {
    let mut blobs = Blobs(key.map(model_stream));
    if &*root.name != "cHcGeometry" {
        return Err(Error::WrongRoot(root.name.to_string()));
    }
    let ids = Ids::new(root);

    let mut transforms = read_transforms(root)?;

    let data = ids
        .object(root, "VertexData")
        .ok_or(Error::Missing("VertexData"))?;
    let mut vertex_buffers = Vec::new();
    let mut buffer_of_type = HashMap::new();
    let buffers = list(data, "VertexBuffer").ok_or(Error::Missing("VertexBuffer"))?;
    for element in ids.objects(buffers) {
        let vertex_type = ids
            .object(element, "VertexType")
            .ok_or(Error::Missing("VertexType"))?;
        buffer_of_type
            .entry(vertex_type.id)
            .or_insert(vertex_buffers.len());
        let data = blobs.next(element, "vertex data")?;
        vertex_buffers.push(read_vertices(element, vertex_type, &data)?);
    }
    let index_buffer = ids
        .object(data, "IndexBuffer")
        .ok_or(Error::Missing("IndexBuffer"))?;
    let source_indices = read_indices(index_buffer, &blobs.next(index_buffer, "index data")?)?;

    let mut materials = Vec::new();
    let mut material_of_id = HashMap::new();
    let material_list = list(root, "Material").ok_or(Error::Missing("Material"))?;
    for element in ids.objects(material_list) {
        let buffer = ids
            .object(element, "VertexType")
            .and_then(|vertex_type| buffer_of_type.get(&vertex_type.id))
            .copied();
        material_of_id.insert(element.id, (materials.len(), buffer));
        materials.push(read_material(element)?);
    }

    let mut walker = Walker {
        ids: &ids,
        materials: &material_of_id,
        skins: Skins::new(&transforms),
        transform_count: transforms.len(),
        vertex_buffers: &vertex_buffers,
        source_indices: &source_indices,
        indices: Vec::new(),
        draws: Vec::new(),
    };
    if let Some(graph) = list(root, "Root") {
        for node in ids.objects(graph) {
            walker.node(node, &Scope::default())?;
        }
    }
    let Walker {
        indices,
        draws,
        skins,
        ..
    } = walker;
    transforms.extend(skins.into_added());

    let extent = |name| {
        field(root, name)
            .and_then(floats::<4>)
            .map(|[x, y, z, _]| [x, y, z])
    };
    Ok(Model {
        materials,
        transforms,
        vertex_buffers,
        indices,
        draws,
        min: extent("RootMinExtents").unwrap_or_default(),
        max: extent("RootMaxExtents").unwrap_or_default(),
    })
}

fn read_transforms(root: &Element) -> Result<Vec<Transform>, Error> {
    let column = |name: &'static str| list(root, name).ok_or(Error::Missing(name));
    let matrices: Vec<[f32; 16]> = column("SourceLToPTransform")?
        .children
        .iter()
        .map(|node| floats(node).ok_or(Error::Missing("transform matrix")))
        .collect::<Result<_, _>>()?;
    let parents: Vec<i64> = values(column("TransformDependency")?)
        .filter_map(integer)
        .collect();
    let names: Vec<&str> = values(column("TransformName")?)
        .filter_map(string)
        .collect();
    if parents.len() != matrices.len() || names.len() != matrices.len() {
        return Err(Error::Inconsistent(
            "transform lists have different lengths",
        ));
    }
    let total = matrices.len();
    let transforms: Vec<Transform> = matrices
        .into_iter()
        .zip(parents)
        .zip(names)
        .map(|((local, parent), name)| {
            let parent = match parent {
                -1 => None,
                index => Some(
                    usize::try_from(index)
                        .ok()
                        .filter(|&index| index < total)
                        .ok_or(Error::Inconsistent("transform parent out of range"))?,
                ),
            };
            Ok(Transform {
                name: name.to_owned(),
                parent,
                local,
            })
        })
        .collect::<Result<_, Error>>()?;

    for start in 0..total {
        let mut current = transforms[start].parent;
        let mut steps = 0;
        while let Some(index) = current {
            steps += 1;
            if steps > total {
                return Err(Error::Inconsistent("transform parents form a loop"));
            }
            current = transforms[index].parent;
        }
    }
    Ok(transforms)
}

/// Where one part of a vertex goes.
#[derive(Clone, Copy, PartialEq)]
enum Part {
    Position,
    Normal,
    Uv(usize),
    Tangent,
    Colour,
    Weights,
    Bones,
    Skip,
}

fn read_vertices(
    buffer: &Element,
    vertex_type: &Element,
    data: &[u8],
) -> Result<VertexBuffer, Error> {
    let layout = match &*vertex_type.name {
        "cHcVertexTypeFVF" => fvf_layout(count(vertex_type, "FVF")?)?,
        "cHcVertexTypeDeclarationDx" => declared_layout(vertex_type)?,
        other => {
            return Err(Error::Unknown {
                field: "vertex type",
                value: other.to_owned(),
            });
        }
    };
    let stride: usize = layout.iter().map(|&(_, size)| size).sum();
    let total = count(buffer, "NumVertices")?;
    if total.checked_mul(stride) != Some(data.len()) || stride == 0 {
        return Err(Error::Inconsistent("vertex data does not match its size"));
    }
    let skinned = [Part::Weights, Part::Bones]
        .iter()
        .all(|wanted| layout.iter().any(|(part, _)| part == wanted));
    let mut skin = Vec::new();
    let vertices = data
        .chunks_exact(stride)
        .map(|mut bytes| {
            let mut influence = Influence::default();
            let mut vertex = Vertex {
                position: [0.0; 3],
                normal: [0.0; 3],
                uv: [[0.0; 2]; UV_SETS],
                tangent: [0.0; 3],
                colour: [255; 4],
            };
            for &(part, size) in &layout {
                let (value, rest) = bytes.split_at(size);
                bytes = rest;
                match part {
                    Part::Position => vertex.position = read_floats(value),
                    Part::Normal => vertex.normal = read_floats(value),
                    Part::Uv(set) => vertex.uv[set] = read_floats(value),
                    Part::Tangent => vertex.tangent = read_floats(value),
                    Part::Colour => {
                        if let &[blue, green, red, alpha] = value {
                            vertex.colour = [red, green, blue, alpha];
                        }
                    }
                    Part::Weights => influence.weights = read_floats(value),
                    // Written as floats, but always whole numbers.
                    Part::Bones => {
                        influence.bones = read_floats(value).map(|bone: f32| bone.round() as u8);
                    }
                    Part::Skip => {}
                }
            }
            if skinned {
                skin.push(influence);
            }
            vertex
        })
        .collect();
    Ok(VertexBuffer { vertices, skin })
}

/// Floats missing from `bytes` are 0.
fn read_floats<const N: usize>(bytes: &[u8]) -> [f32; N] {
    let (chunks, _) = bytes.as_chunks::<4>();
    std::array::from_fn(|i| chunks.get(i).copied().map_or(0.0, f32::from_le_bytes))
}

fn declared_layout(vertex_type: &Element) -> Result<Vec<(Part, usize)>, Error> {
    let parts = list(vertex_type, "Element").ok_or(Error::Missing("Element"))?;
    elements(parts)
        .map(|element| {
            let kind = text(element, "Type").ok_or(Error::Missing("Type"))?;
            let size = match kind {
                "D3DDECLTYPE_FLOAT2" => 8,
                "D3DDECLTYPE_FLOAT3" => 12,
                "D3DDECLTYPE_FLOAT4" => 16,
                "D3DDECLTYPE_D3DCOLOR" => 4,
                _ => {
                    return Err(Error::Unknown {
                        field: "Type",
                        value: kind.to_owned(),
                    });
                }
            };
            let index = value(element, "UsageIndex").and_then(integer).unwrap_or(0);
            let part = match (text(element, "Usage").unwrap_or_default(), index, size) {
                ("D3DDECLUSAGE_POSITION", 0, _) => Part::Position,
                ("D3DDECLUSAGE_NORMAL", 0, _) => Part::Normal,
                ("D3DDECLUSAGE_TEXCOORD", set, _) if (set as usize) < UV_SETS => {
                    Part::Uv(set as usize)
                }
                ("D3DDECLUSAGE_TANGENT", 0, _) => Part::Tangent,
                ("D3DDECLUSAGE_COLOR", 0, 4) => Part::Colour,
                ("D3DDECLUSAGE_BLENDWEIGHT", 0, 16) => Part::Weights,
                ("D3DDECLUSAGE_BLENDINDICES", 0, 16) => Part::Bones,
                _ => Part::Skip,
            };
            Ok((part, size))
        })
        .collect()
}

/// Layout for a Direct3D 9 flexible-vertex-format number.
fn fvf_layout(fvf: usize) -> Result<Vec<(Part, usize)>, Error> {
    const POSITION_MASK: usize = 0x00e;
    const XYZ: usize = 0x002;
    const XYZ_AND_3_WEIGHTS: usize = 0x00a;
    const NORMAL: usize = 0x010;
    const DIFFUSE: usize = 0x040;
    const UV_SETS_SHIFT: usize = 8;
    const KNOWN: usize = POSITION_MASK | NORMAL | DIFFUSE | 0xf << UV_SETS_SHIFT;

    let unknown = || Error::Unknown {
        field: "FVF",
        value: fvf.to_string(),
    };
    if fvf & !KNOWN != 0 {
        return Err(unknown());
    }
    let mut layout = vec![(Part::Position, 12)];
    match fvf & POSITION_MASK {
        XYZ => {}
        // The three "weights" hold the normal.
        XYZ_AND_3_WEIGHTS => layout.push((Part::Normal, 12)),
        _ => return Err(unknown()),
    }
    if fvf & NORMAL != 0 {
        layout.push((Part::Normal, 12));
    }
    if fvf & DIFFUSE != 0 {
        layout.push((Part::Colour, 4));
    }
    for set in 0..fvf >> UV_SETS_SHIFT {
        layout.push((
            if set < UV_SETS {
                Part::Uv(set)
            } else {
                Part::Skip
            },
            8,
        ));
    }
    Ok(layout)
}

fn read_indices(buffer: &Element, data: &[u8]) -> Result<Vec<u16>, Error> {
    if count(buffer, "BytesPerIndex")? != 2 {
        return Err(Error::Inconsistent("indices are not 2 bytes each"));
    }
    let (pairs, rest) = data.as_chunks::<2>();
    if !rest.is_empty() || pairs.len() != count(buffer, "NumIndices")? {
        return Err(Error::Inconsistent("index data does not match its size"));
    }
    Ok(pairs.iter().copied().map(u16::from_le_bytes).collect())
}

fn read_material(element: &Element) -> Result<Material, Error> {
    let blend = match text(element, "FrameAlphaMode") {
        None | Some("ALPHA_MODE_NONE") => AlphaBlend::None,
        Some("ALPHA_MODE_BLEND") => AlphaBlend::Blend,
        Some("ALPHA_MODE_ADD") => AlphaBlend::Add,
        Some("ALPHA_MODE_SUBTRACT") => AlphaBlend::Subtract,
        Some(other) => {
            return Err(Error::Unknown {
                field: "FrameAlphaMode",
                value: other.to_owned(),
            });
        }
    };
    let alpha_test = match text(element, "AlphaTestType") {
        Some("HC_ALPHATEST_GREATER") => {
            let reference = value(element, "AlphaRef").and_then(integer).unwrap_or(127);
            Some(reference.clamp(0, 255) as u8)
        }
        _ => None,
    };

    // Effect materials keep their numbers in a named list, the older classes in fields.
    let number = |name: &str| {
        elements(list(element, "FloatParam")?)
            .find(|parameter| text(parameter, "Name") == Some(name))
            .and_then(|parameter| value(parameter, "Value"))
            .and_then(float)
    };
    let specular_power = number("SPECULARPOWER")
        .or_else(|| value(element, "SpecularPower").and_then(float))
        .unwrap_or(0.0);

    // Each class has its own field for this, and leaves it out when it is false.
    let two_sided = if &*element.name == "cHcEffectMaterialDx" {
        boolean(element, "TwoSided").unwrap_or(false)
    } else {
        !boolean(element, "BackFaceCulled").unwrap_or(false)
    };
    Ok(Material {
        name: text(element, "Name").unwrap_or_default().to_owned(),
        shader: text(element, "ShaderName").unwrap_or_default().to_owned(),
        textures: names(element, "TextureByName"),
        blend,
        alpha_test,
        two_sided,
        depth_write: boolean(element, "ZWriteEnabled").unwrap_or(true),
        visible: boolean(element, "Visible").unwrap_or(true),
        specular_power,
        custom: std::array::from_fn(|i| number(&format!("CUSTOMPARAM{i}")).unwrap_or(0.0)),
        scroll: read_scroll(element),
        frames: read_frames(element),
        animated: &*element.name == "cHcAnimatedMaterial",
    })
}

/// The strings in the list called `name`.
fn names(element: &Element, name: &str) -> Vec<String> {
    list(element, name)
        .into_iter()
        .flat_map(values)
        .filter_map(string)
        .map(str::to_owned)
        .collect()
}

/// The entry for texture coordinates or texture stage 0 in a list of animations.
fn first_animation<'a>(
    material: &'a Element,
    animations: &str,
    target: &str,
) -> Option<&'a Element> {
    elements(list(material, animations)?)
        .find(|entry| value(entry, target).and_then(integer).unwrap_or(0) == 0)
}

fn read_scroll(material: &Element) -> [f32; 2] {
    first_animation(material, "UVController", "UVChannel").map_or([0.0; 2], |controller| {
        ["SpeedU", "SpeedV"].map(|name| value(controller, name).and_then(float).unwrap_or(0.0))
    })
}

fn read_frames(material: &Element) -> Option<TextureFrames> {
    let animator = first_animation(material, "TextureAnimator", "StageIndex")?;
    let textures = names(animator, "Frame");
    (!textures.is_empty()).then(|| TextureFrames {
        per_second: value(animator, "FrameRate").and_then(float).unwrap_or(0.0),
        textures,
    })
}

/// What the nodes above set for the ones below.
#[derive(Clone, Default)]
struct Scope {
    material: Option<(usize, Option<usize>)>,
    /// Set below a node that lists bones: what takes the mesh to the model at rest, and the bones.
    skin: Option<(Option<usize>, Vec<Option<usize>>)>,
    lod: Vec<LodRange>,
    sort: Option<SortPoint>,
    /// Below a material that rays pass through.
    passable: bool,
}

struct Walker<'a> {
    ids: &'a Ids<'a>,
    /// Material index and vertex buffer for each material id.
    materials: &'a HashMap<u32, (usize, Option<usize>)>,
    skins: Skins,
    transform_count: usize,
    vertex_buffers: &'a [VertexBuffer],
    source_indices: &'a [u16],
    indices: Vec<u32>,
    draws: Vec<Draw>,
}

impl<'a> Walker<'a> {
    // Recursion is bounded by the nesting limit of the SERZ reader, but a reference could
    // lead back up, so only nodes written in place are followed.
    fn node(&mut self, node: &'a Element, scope: &Scope) -> Result<(), Error> {
        let mut scope = scope.clone();
        match &*node.name {
            "cHcSGNodeLODSelector" => return self.lod_selector(node, &scope),
            "cHcSGNodeMaterial" => {
                let material = self
                    .ids
                    .object(node, "Material")
                    .ok_or(Error::Missing("Material"))?;
                scope.material = Some(
                    *self
                        .materials
                        .get(&material.id)
                        .ok_or(Error::Inconsistent("material not in the material list"))?,
                );
                scope.passable |= is_passable(material);
            }
            "cHcSGNodeZSorter" => {
                scope.sort = Some(SortPoint {
                    point: point(node, "SortPoint")?,
                    transform: self.transform(node, "TransformID")?,
                });
            }
            "cHcSGNodeBlendTransforms" => {
                let bones = list(node, "TransformID").into_iter().flat_map(values);
                let bones: Vec<Option<usize>> = bones
                    .map(|bone| usize::try_from(integer(bone)?).ok())
                    .map(|bone| bone.filter(|&bone| bone < self.transform_count))
                    .collect();
                scope.skin = Some((self.skins.at_rest(&bones), bones));
            }
            "cHcGeometryNode" | "cHcGeometryNodeSameState" => self.geometry(node, &scope)?,
            // Bounding spheres only cull. Unknown nodes may still have visible children.
            _ => {}
        }
        for child in list(node, "Child").into_iter().flat_map(elements) {
            self.node(child, &scope)?;
        }
        Ok(())
    }

    /// With n distances, the first n children are alternatives. Any after those always show.
    fn lod_selector(&mut self, node: &'a Element, scope: &Scope) -> Result<(), Error> {
        let controller = self
            .ids
            .object(node, "LODController")
            .ok_or(Error::Missing("LODController"))?;
        let distances: Vec<f32> = list(controller, "LOD")
            .into_iter()
            .flat_map(values)
            .filter_map(float)
            .collect();
        let point = point(node, "Point")?;
        let transform = self.transform(node, "TransformID")?;
        for (i, child) in list(node, "Child")
            .into_iter()
            .flat_map(elements)
            .enumerate()
        {
            let mut scope = scope.clone();
            if let Some(&nearer_than) = distances.get(i) {
                let further_than = i.checked_sub(1).map(|previous| distances[previous]);
                scope.lod.push(LodRange {
                    point,
                    transform,
                    further_than,
                    nearer_than,
                    coarsest: i + 1 == distances.len(),
                });
            }
            self.node(child, &scope)?;
        }
        Ok(())
    }

    fn geometry(&mut self, node: &'a Element, scope: &Scope) -> Result<(), Error> {
        let (material, buffer) = scope
            .material
            .ok_or(Error::Inconsistent("geometry has no material"))?;
        let (transform, bones) = match &scope.skin {
            Some((at_rest, bones)) => (*at_rest, bones.as_slice()),
            None => (self.transform(node, "PrimaryTransformID")?, [].as_slice()),
        };
        let named = self.ids.object(node, "NamedObject");
        let collidable = !scope.passable && !named.is_some_and(is_passable);
        for set in list(node, "PrimitiveSetByDesc")
            .into_iter()
            .flat_map(elements)
        {
            let vertex_buffer = buffer.ok_or(Error::Inconsistent(
                "no vertex buffer has the material's type",
            ))?;
            let (base_vertex, first_index, index_count) = self.primitives(set, vertex_buffer)?;
            if index_count == 0 {
                continue;
            }
            // Without weights nothing says which bone moves what.
            let skinned = !self.vertex_buffers[vertex_buffer].skin.is_empty();
            self.draws.push(Draw {
                material,
                transform,
                bones: if skinned { bones.to_vec() } else { Vec::new() },
                vertex_buffer,
                base_vertex,
                first_index,
                index_count,
                lod: scope.lod.clone(),
                sort: scope.sort,
                collidable,
            });
        }
        Ok(())
    }

    /// Adds the triangles of one primitive set and returns the base vertex and index range.
    fn primitives(
        &mut self,
        set: &Element,
        vertex_buffer: usize,
    ) -> Result<(u32, u32, u32), Error> {
        let primitives = count(set, "NumPrimitives")?;
        let start = count(set, "IndexArrayStart")?;
        let base = count(set, "VertexIndexBase")?;
        let kind = text(set, "PrimitiveType").ok_or(Error::Missing("PrimitiveType"))?;
        let length = match kind {
            _ if primitives == 0 => Some(0),
            "PRIMTYPE_TRIANGLELIST" => primitives.checked_mul(3),
            "PRIMTYPE_TRIANGLESTRIP" => primitives.checked_add(2),
            _ => {
                return Err(Error::Unknown {
                    field: "PrimitiveType",
                    value: kind.to_owned(),
                });
            }
        };
        let source = length
            .and_then(|length| self.source_indices.get(start..start.checked_add(length)?))
            .ok_or(Error::Inconsistent("primitives use indices past the end"))?;
        let vertices = self.vertex_buffers[vertex_buffer].vertices.len();
        if source
            .iter()
            .any(|&index| base.saturating_add(index.into()) >= vertices)
        {
            return Err(Error::Inconsistent("primitives use vertices past the end"));
        }

        let first = self.indices.len();
        let mut add = |[a, b, c]: [u16; 3]| {
            // Strips are joined with triangles that have no area.
            if a != b && b != c && a != c {
                self.indices.extend([a, b, c].map(u32::from));
            }
        };
        if kind == "PRIMTYPE_TRIANGLESTRIP" {
            for (i, corners) in source.windows(3).enumerate() {
                // Every other triangle of a strip runs the other way round.
                let second = if i % 2 == 0 { 1 } else { 2 };
                add([corners[0], corners[second], corners[3 - second]]);
            }
        } else {
            for corners in source.as_chunks::<3>().0 {
                add(*corners);
            }
        }
        let added = self.indices.len() - first;
        let narrow = |v: usize| {
            u32::try_from(v).map_err(|_| Error::Inconsistent("the model has too many indices"))
        };
        Ok((narrow(base)?, narrow(first)?, narrow(added)?))
    }

    /// −1 means no transform; a missing field means transform 0.
    fn transform(&self, node: &Element, name: &str) -> Result<Option<usize>, Error> {
        match value(node, name).and_then(integer).unwrap_or(0) {
            -1 => Ok(None),
            index => usize::try_from(index)
                .ok()
                .filter(|&index| index < self.transform_count)
                .map(Some)
                .ok_or(Error::Inconsistent("transform index out of range")),
        }
    }
}

/// Whether a material or named object lets rays through.
fn is_passable(of: &Element) -> bool {
    boolean(of, "Collidable") == Some(false)
}

fn point(node: &Element, name: &'static str) -> Result<[f32; 3], Error> {
    let [x, y, z, _] = field(node, name)
        .and_then(floats::<4>)
        .ok_or(Error::Missing(name))?;
    Ok([x, y, z])
}

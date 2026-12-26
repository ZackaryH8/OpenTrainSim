//! The game's named fixed-function shaders, which it reads from `Dev/StandardShaders.shaders` when
//! the display starts (spec: `formats/shaders.md`, "Named fixed-function shaders").
//!
//! Each shader is a cascade of Direct3D 9 texture stages. The numbers are kept as Direct3D has
//! them (`D3DTOP_*`, `D3DTA_*`, `D3DTTFF_*`), so that the renderer can follow them exactly.

use std::borrow::Cow;
use std::collections::HashMap;
use std::path::Path;

use roxmltree::{Document, Node, ParsingOptions};

use crate::Error;

#[cfg(test)]
mod tests;

/// Where the file is, under the folder that holds `Assets`.
pub const SHADER_FILE: &str = "Dev/StandardShaders.shaders";

/// The Direct3D 9 texture stage states the game takes from the file, by number.
const COLOR_OP: u32 = 1;
const COLOR_ARG1: u32 = 2;
const COLOR_ARG2: u32 = 3;
const ALPHA_OP: u32 = 4;
const ALPHA_ARG1: u32 = 5;
const ALPHA_ARG2: u32 = 6;
const TEXTURE_TRANSFORM_FLAGS: u32 = 24;
/// `D3DTTFF_COUNT2`: two texture coordinates go through the stage's texture matrix.
const COUNT2: u32 = 2;

/// Every shader in the file that has a version for the PC.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct NamedShaders {
    /// By lower-case name.
    by_name: HashMap<String, NamedShader>,
}

/// One named shader, as the PC draws it.
#[derive(Debug, Clone, PartialEq)]
pub struct NamedShader {
    pub name: String,
    /// Such as `VertexPrelitDualUV`: a type in the file's schema.
    pub vertex_format: String,
    /// Best first. The game uses the first that the hardware can do.
    pub techniques: Vec<Technique>,
}

/// One way to draw a shader.
#[derive(Debug, Clone, PartialEq)]
pub struct Technique {
    /// A program in `Dev/Shaders/<name>.vsh`.
    pub vertex_shader: Option<String>,
    /// `Flags="USE_SOFTWARE_TRANSFORM"`.
    pub software_transform: bool,
    /// What the hardware needs, such as `TextureStages` at least `2`.
    pub requirements: Vec<Requirement>,
    pub passes: Vec<RenderPass>,
    /// Empty for a prelit shader, whose vertex colours are the light.
    pub lights: Vec<LightKind>,
}

/// Something the hardware must have to use a technique.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Requirement {
    pub feature: String,
    pub minimum: String,
}

/// A fixed-function light that a lit technique uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LightKind {
    Point,
    Directional,
    Spot,
}

/// One draw of the surface.
#[derive(Debug, Clone, PartialEq)]
pub struct RenderPass {
    pub blend: PassBlend,
    /// In order: each takes what the one before it made as `D3DTA_CURRENT`.
    pub stages: Vec<RenderStage>,
}

/// How a pass is blended with what is already drawn. The Direct3D source and destination factors
/// are given for each.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PassBlend {
    /// One, zero. Also what an unknown name gives.
    #[default]
    None,
    /// Source alpha, one.
    Add,
    /// Source alpha, one minus source alpha.
    Blend,
    /// Zero, source colour.
    Modulate,
    /// Zero, source alpha.
    MulAlpha,
    /// Destination alpha, one.
    AddDestination,
}

/// One texture stage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RenderStage {
    /// Which of the material's textures. `None` for none.
    pub texture: Option<usize>,
    pub coordinates: Coordinates,
    pub colour: Operation,
    pub alpha: Operation,
    /// `D3DTSS_TEXTURETRANSFORMFLAGS`. `D3DTTFF_COUNT2` (2) makes the texture move as the
    /// material says.
    pub transform_flags: u32,
}

/// Where a stage's texture coordinates come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Coordinates {
    /// One of the vertex's sets.
    Set(u32),
    /// The normal, in camera space.
    Normal,
    /// The direction of view mirrored in the surface, in camera space.
    Reflection,
}

/// A `D3DTOP_*` and its two `D3DTA_*` arguments.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Operation {
    pub op: u32,
    pub arg1: u32,
    pub arg2: u32,
}

impl NamedShaders {
    /// Reads the file of the game installed in `game`, the folder that holds `Assets`.
    pub fn of_game(game: &Path) -> Result<Self, Error> {
        let path =
            crate::find_ignoring_case(game, SHADER_FILE).ok_or(Error::Missing(SHADER_FILE))?;
        let bytes = std::fs::read(path).map_err(|_| Error::Missing(SHADER_FILE))?;
        Self::parse(&String::from_utf8_lossy(&bytes))
    }

    /// Reads the text of a `.shaders` file.
    pub fn parse(text: &str) -> Result<Self, Error> {
        let text = declare_prefixes(text);
        let options = ParsingOptions {
            allow_dtd: true,
            ..Default::default()
        };
        let document =
            Document::parse_with_options(&text, options).map_err(|e| Error::Xml(e.to_string()))?;
        let root = document.root_element();
        let schema = StageSchema::read(root)?;
        let mut by_name = HashMap::new();
        for shader in children(root, "Shader") {
            if let Some(shader) = read_shader(shader, &schema)? {
                by_name.insert(shader.name.to_lowercase(), shader);
            }
        }
        Ok(Self { by_name })
    }

    /// Ignores case.
    pub fn get(&self, name: &str) -> Option<&NamedShader> {
        self.by_name.get(&name.to_lowercase())
    }

    /// How many shaders there are.
    pub fn len(&self) -> usize {
        self.by_name.len()
    }

    /// Whether there are none.
    pub fn is_empty(&self) -> bool {
        self.by_name.is_empty()
    }
}

impl NamedShader {
    /// The technique the game draws with. Every requirement in the shipped file is met by any GPU
    /// that runs this engine, so it is the first.
    pub fn technique(&self) -> Option<&Technique> {
        self.techniques.first()
    }
}

impl Technique {
    /// Whether the fixed-function lights are on, which makes `D3DTA_DIFFUSE` the lit colour
    /// instead of the vertex colour.
    pub fn is_lit(&self) -> bool {
        !self.lights.is_empty()
    }
}

/// The file uses the prefix `ext:` without declaring it, which the game's reader allows. Declares
/// every prefix that attributes use on the root element, so that a strict reader takes it too.
fn declare_prefixes(text: &str) -> Cow<'_, str> {
    let mut prefixes: Vec<&str> = Vec::new();
    for (at, _) in text.match_indices(':') {
        let before = &text[..at];
        let start = before
            .rfind(|c: char| !(c.is_alphanumeric() || matches!(c, '_' | '-' | '.')))
            .map_or(0, |i| i + 1);
        let prefix = &before[start..];
        let after = text[at + 1..].trim_start_matches(|c: char| c.is_alphanumeric() || c == '_');
        let is_attribute =
            before[..start].ends_with(char::is_whitespace) && after.trim_start().starts_with('=');
        if is_attribute && !prefix.is_empty() && prefix != "xmlns" && !prefixes.contains(&prefix) {
            prefixes.push(prefix);
        }
    }
    let declared = |prefix: &str| text.contains(&format!("xmlns:{prefix}="));
    prefixes.retain(|prefix| !declared(prefix));
    let Some(root) = root_name_end(text) else {
        return Cow::Borrowed(text);
    };
    if prefixes.is_empty() {
        return Cow::Borrowed(text);
    }
    let declarations: String = prefixes
        .iter()
        .map(|prefix| format!(" xmlns:{prefix}=\"urn:undeclared:{prefix}\""))
        .collect();
    Cow::Owned(format!("{}{declarations}{}", &text[..root], &text[root..]))
}

/// Just past the name of the root element.
fn root_name_end(text: &str) -> Option<usize> {
    let mut from = 0;
    loop {
        let at = from + text[from..].find('<')?;
        let next = text[at + 1..].chars().next()?;
        if next.is_alphabetic() || next == '_' {
            let name = &text[at + 1..];
            let length = name
                .find(|c: char| c.is_whitespace() || c == '>' || c == '/')
                .unwrap_or(name.len());
            return Some(at + 1 + length);
        }
        from = at + 1;
    }
}

/// The attributes of `D3DTextureStageVars` in the schema: which state each sets, and its default.
struct StageSchema {
    states: Vec<(String, u32, String)>,
}

impl StageSchema {
    fn read(root: Node) -> Result<Self, Error> {
        let definition = children(root, "schema")
            .flat_map(|schema| children(schema, "defElement"))
            .find(|element| {
                element.attribute("Name").or(element.attribute("name"))
                    == Some("D3DTextureStageVars")
            });
        let mut states = Vec::new();
        for attribute in definition
            .into_iter()
            .flat_map(|d| children(d, "attribute"))
        {
            let name = attribute.attribute("name").unwrap_or_default();
            let state = attribute
                .attributes()
                .find(|a| a.name() == "textureStageStatePC")
                .map(|a| number(a.value()))
                .transpose()?;
            if let Some(state) = state {
                let default = attribute.attribute("default").unwrap_or("0");
                states.push((name.to_owned(), state, default.to_owned()));
            }
        }
        Ok(Self { states })
    }
}

fn read_shader(shader: Node, schema: &StageSchema) -> Result<Option<NamedShader>, Error> {
    let name = shader.attribute("Name").unwrap_or_default().to_owned();
    let Some(platform) = children(shader, "PlatformShader").find(|p| {
        p.attribute("Platform")
            .is_some_and(|p| p.eq_ignore_ascii_case("PC"))
    }) else {
        return Ok(None);
    };
    let techniques = children(platform, "Technique")
        .map(|technique| read_technique(technique, schema))
        .collect::<Result<_, _>>()?;
    Ok(Some(NamedShader {
        name,
        vertex_format: platform
            .attribute("VertexFormat")
            .unwrap_or_default()
            .to_owned(),
        techniques,
    }))
}

fn read_technique(technique: Node, schema: &StageSchema) -> Result<Technique, Error> {
    let requirements = list(technique, "Requirements")
        .filter_map(|entry| {
            let (feature, minimum) = entry.split_once(',')?;
            Some(Requirement {
                feature: feature.trim().to_owned(),
                minimum: minimum.trim().to_owned(),
            })
        })
        .collect();
    let lights = list(technique, "Lights")
        .map(|kind| match kind {
            "POINT" => LightKind::Point,
            "SPOT" => LightKind::Spot,
            // As in the game, anything else is directional.
            _ => LightKind::Directional,
        })
        .collect();
    let passes = children(technique, "RenderPass")
        .map(|pass| {
            let stages = children(pass, "RenderStage")
                .map(|stage| read_stage(stage, schema))
                .collect::<Result<_, _>>()?;
            Ok(RenderPass {
                blend: pass_blend(pass.attribute("AlphaOp").unwrap_or("NONE")),
                stages,
            })
        })
        .collect::<Result<_, Error>>()?;
    Ok(Technique {
        vertex_shader: technique
            .attribute("VertexShader")
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .map(str::to_owned),
        software_transform: technique.attribute("Flags").is_some_and(|flags| {
            flags
                .split(['|', ' ', ';'])
                .any(|f| f == "USE_SOFTWARE_TRANSFORM")
        }),
        requirements,
        passes,
        lights,
    })
}

fn pass_blend(name: &str) -> PassBlend {
    let names = [
        ("NONE", PassBlend::None),
        ("ADD", PassBlend::Add),
        ("BLEND", PassBlend::Blend),
        ("MODULATE", PassBlend::Modulate),
        ("MULALPHA", PassBlend::MulAlpha),
        ("ADDDESTINATION", PassBlend::AddDestination),
    ];
    names
        .into_iter()
        .find(|(known, _)| name.trim().eq_ignore_ascii_case(known))
        .map_or(PassBlend::None, |(_, blend)| blend)
}

fn read_stage(stage: Node, schema: &StageSchema) -> Result<RenderStage, Error> {
    let channel = stage.attribute("UVChannel").unwrap_or("0").trim();
    let coordinates = if channel.eq_ignore_ascii_case("REFLECTION") {
        Coordinates::Reflection
    } else if channel.eq_ignore_ascii_case("NORMAL") {
        Coordinates::Normal
    } else {
        Coordinates::Set(number(channel)?)
    };
    let texture = integer(stage.attribute("TextureIndex").unwrap_or("0"))?;
    // Without its own states a stage multiplies its texture with what came before.
    let mut states = [
        (COLOR_OP, 4),
        (COLOR_ARG1, 2),
        (COLOR_ARG2, 1),
        (ALPHA_OP, 4),
        (ALPHA_ARG1, 2),
        (ALPHA_ARG2, 1),
        (TEXTURE_TRANSFORM_FLAGS, 0),
    ];
    if let Some(vars) = children(stage, "D3DTextureStageVars").next() {
        // With them, every state in the schema is set, from its default where it is not given.
        for (name, state, default) in &schema.states {
            let value = number(vars.attribute(name.as_str()).unwrap_or(default))?;
            if let Some(slot) = states.iter_mut().find(|(s, _)| s == state) {
                slot.1 = value;
            }
        }
    }
    let state = |wanted| states.iter().find(|(s, _)| *s == wanted).map_or(0, |s| s.1);
    let generated = !matches!(coordinates, Coordinates::Set(_));
    Ok(RenderStage {
        texture: usize::try_from(texture).ok(),
        coordinates,
        colour: Operation {
            op: state(COLOR_OP),
            arg1: state(COLOR_ARG1),
            arg2: state(COLOR_ARG2),
        },
        alpha: Operation {
            op: state(ALPHA_OP),
            arg1: state(ALPHA_ARG1),
            arg2: state(ALPHA_ARG2),
        },
        // The game makes generated coordinates go through the texture matrix.
        transform_flags: if generated {
            COUNT2
        } else {
            state(TEXTURE_TRANSFORM_FLAGS)
        },
    })
}

fn children<'a, 'input>(
    node: Node<'a, 'input>,
    name: &'static str,
) -> impl Iterator<Item = Node<'a, 'input>> {
    node.children()
        .filter(move |child| child.is_element() && child.tag_name().name() == name)
}

/// The entries of an element whose text is a list ending each entry in `;`.
fn list<'a>(node: Node<'a, '_>, name: &'static str) -> impl Iterator<Item = &'a str> {
    children(node, name)
        .filter_map(|element| element.text())
        .flat_map(|text| text.split(';'))
        .map(str::trim)
        .filter(|entry| !entry.is_empty())
}

fn number(text: &str) -> Result<u32, Error> {
    text.trim().parse().map_err(|_| Error::Unknown {
        field: "number",
        value: text.to_owned(),
    })
}

fn integer(text: &str) -> Result<i32, Error> {
    text.trim().parse().map_err(|_| Error::Unknown {
        field: "number",
        value: text.to_owned(),
    })
}

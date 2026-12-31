//! Loads models, cross-sections and textures from the game's own files.
//!
//! Specs: `tsc-spec/specs/formats/geopcdx.md`, `tgpcdx.md` and `xsec.md`.

mod animation;
mod archive;
mod cross_section;
mod crypt;
mod cube_map;
mod dds;
mod decode;
mod error;
mod files;
mod library;
mod model;
mod named_shaders;
mod pak;
mod path;
mod phrases;
#[cfg(test)]
mod testing;
mod texture;
mod tree;

pub use animation::{Animation, Pose, RotationKey, Track, read_animation};
pub use archive::Archive;
pub use cross_section::{Outline, Segment, read_cross_sections};
pub use crypt::{Rc4, decrypt_sbn, md5, model_stream, read_pack_key};
pub use cube_map::{CubeMap, read_cube_map};
pub use dds::read_dds;
pub use error::Error;
pub use files::{find_file, list_folder, read_file};
pub use library::{Library, Pack, find_in_season};
pub use model::{
    AlphaBlend, Draw, Influence, LodRange, Material, Model, SortPoint, TextureFrames, Transform,
    UV_SETS, Vertex, VertexBuffer, read_model, read_model_with_key,
};
pub use named_shaders::{
    Coordinates, LightKind, NamedShader, NamedShaders, Operation, PassBlend, RenderPass,
    RenderStage, Requirement, SHADER_FILE, Technique,
};
pub use pak::{Pak, PakEntry, file_time};
pub use path::{find_ignoring_case, resolve_texture};
pub use phrases::Phrases;
pub use texture::{Image, PixelFormat, Texture, read_texture};

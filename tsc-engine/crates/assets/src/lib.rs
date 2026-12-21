//! Loads models, cross-sections and textures from the game's own files.
//!
//! Specs: `tsc-spec/specs/formats/geopcdx.md`, `tgpcdx.md` and `xsec.md`.

mod animation;
mod archive;
mod cross_section;
mod crypt;
mod error;
mod library;
mod model;
mod path;
#[cfg(test)]
mod testing;
mod texture;
mod tree;

pub use animation::{Animation, Pose, RotationKey, Track, read_animation};
pub use archive::Archive;
pub use cross_section::{Outline, Segment, read_cross_sections};
pub use crypt::{Rc4, decrypt_sbn, md5, model_stream, read_pack_key};
pub use error::Error;
pub use library::Library;
pub use model::{
    AlphaBlend, Draw, LodRange, Material, Model, SortPoint, TextureFrames, Transform, Vertex,
    VertexBuffer, read_model, read_model_with_key,
};
pub use path::{find_ignoring_case, resolve_texture};
pub use texture::{Image, PixelFormat, Texture, read_texture};

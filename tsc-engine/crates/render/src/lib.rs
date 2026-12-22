//! Draws models and ground with `wgpu`. Knows nothing about the simulation.
//!
//! World positions are `f64` and everything is moved next to the camera before it becomes
//! `f32`, so drawing is as exact far from the world origin as it is near it.
//! Colours are lit as they are stored, without converting from sRGB, as the original does.

mod camera;
mod ground;
mod model;
mod overlay;
mod pick;
mod renderer;
mod texture;

pub use camera::Camera;
pub use ground::{
    Ground, GroundPictures, GroundPoint, GroundTile, GroundTileData, GroundTileLayer,
};
pub use model::{GpuModel, NodePose, Placement};
pub use overlay::{Image, Overlay};
pub use pick::PickMesh;
pub use renderer::{Batch, Environment, Light, REQUIRED_FEATURES, Renderer, Scene, Uploader};
pub use texture::GpuTexture;

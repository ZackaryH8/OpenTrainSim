//! Which animations of a model are at what time (spec: `animation.md`).
//!
//! The pieces here only keep times. Putting a clip at a time on the nodes of a model is
//! [`Clips::apply`]'s answer: poses for the nodes, for the caller to give to the renderer.

mod clips;
mod exterior;

pub use clips::{Clips, NodePose};
pub use exterior::Exterior;

//! The render passes of the scene. Water and wet glass split it, each pass going on from the one
//! before.

use super::post::Targets;

/// What comes after a pass over the scene.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Next {
    /// Another one on the same picture.
    More,
    /// Another one that reads the picture as it is by then.
    Glass,
    /// None. This becomes of the depths.
    Nothing(wgpu::StoreOp),
}

/// What one of the passes over the scene starts and ends with.
#[derive(Debug, Clone, Copy)]
pub(super) struct Part {
    /// The colour to start with. Without one it goes on from the pass before.
    pub begins: Option<wgpu::Color>,
    /// It reads the depths, so they cannot be changed.
    pub reads_depths: bool,
    /// What is kept for what follows.
    pub next: Next,
}

/// Begins a pass over the scene, whose finished picture is `view`.
pub(super) fn scene_pass<'a>(
    encoder: &'a mut wgpu::CommandEncoder,
    targets: &Targets,
    view: &wgpu::TextureView,
    part: Part,
) -> wgpu::RenderPass<'a> {
    let Part {
        begins,
        reads_depths,
        next,
    } = part;
    let keep = wgpu::StoreOp::Store;
    let (depths, stencil, samples) = match next {
        // Only what comes of the samples is needed in the end.
        Next::Nothing(depths) => (depths, wgpu::StoreOp::Discard, wgpu::StoreOp::Discard),
        Next::More | Next::Glass => (keep, keep, keep),
    };
    let (colour, resolve_target, store) = match &targets.colour {
        Some(colour) => (colour, (next != Next::More).then_some(view), samples),
        None => (view, None, keep),
    };
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: None,
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: colour,
            depth_slice: None,
            resolve_target,
            ops: wgpu::Operations {
                load: begins.map_or(wgpu::LoadOp::Load, wgpu::LoadOp::Clear),
                store,
            },
        })],
        depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
            view: &targets.depth,
            depth_ops: (!reads_depths).then(|| wgpu::Operations {
                load: begins.map_or(wgpu::LoadOp::Load, |_| wgpu::LoadOp::Clear(0.0)),
                store: depths,
            }),
            stencil_ops: (!reads_depths).then(|| wgpu::Operations {
                load: begins.map_or(wgpu::LoadOp::Load, |_| wgpu::LoadOp::Clear(0)),
                store: stencil,
            }),
        }),
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    })
}

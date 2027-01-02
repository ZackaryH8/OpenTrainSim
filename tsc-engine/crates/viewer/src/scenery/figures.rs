//! The people on platforms: their models and how those move.

use passengers::{Clip, Playing};
use world::ObjectBlueprint;

use super::crowd::apply;
use super::*;

/// What a person is drawn with.
pub struct Figure {
    parts: Vec<Part>,
    waits: Vec<Arc<Animation>>,
    walk: Option<Arc<Animation>>,
    shuffle: Option<Arc<Animation>>,
    /// How each part stands far away, where it need not move.
    still: Vec<NodePose>,
}

impl Loader {
    /// `None` if the blueprint has no model to draw.
    pub fn figure(&self, id: &BlueprintId) -> Option<Figure> {
        let bytes = self
            .library
            .read_blueprint(&id.provider, &id.product, &id.path)?
            .ok()?;
        let blueprint = ObjectBlueprint::read(&bytes).ok()?;
        let parts = self.parts(id, Self::DEPTH).to_vec();
        if parts.is_empty() {
            return None;
        }
        let named = |wanted: &dyn Fn(&str) -> bool| {
            let clips = blueprint.named_animations.iter();
            let clips = clips.filter(|(id, _)| wanted(&id.to_lowercase()));
            let clips: Vec<_> = clips.filter_map(|(_, path)| self.animation(path)).collect();
            clips
        };
        let mut figure = Figure {
            parts,
            waits: named(&|id| id.starts_with("wait")),
            walk: named(&|id| id == "walk").pop(),
            shuffle: named(&|id| id == "shuffle").pop(),
            still: Vec::new(),
        };
        let standing = Playing {
            clip: Clip::Wait(0),
            time: 0.0,
            before: None,
        };
        figure.still = (0..figure.parts.len())
            .map(|part| figure.pose(part, &standing, 1.0))
            .collect();
        Some(figure)
    }
}

impl Figure {
    /// Seconds each of the clips for standing about takes.
    pub fn waits(&self) -> Vec<f32> {
        self.waits.iter().map(|clip| clip.duration).collect()
    }

    /// Its models, from each to the person, and what the character says of its palettes.
    pub fn parts(&self) -> impl Iterator<Item = (&Arc<GpuModel>, Mat4, [Option<u8>; 2])> {
        let parts = self.parts.iter();
        parts.map(|part| (&part.model, part.to_object, part.palettes))
    }

    /// How a part stands far away.
    pub fn still(&self, part: usize) -> Option<&NodePose> {
        self.still.get(part)
    }

    fn clip(&self, clip: Clip) -> Option<&Animation> {
        match clip {
            Clip::Wait(at) => self.waits.get(at),
            Clip::Walk => self.walk.as_ref(),
            Clip::Shuffle => self.shuffle.as_ref(),
        }
        .map(|clip| &**clip)
    }

    /// Where the nodes of a part are.
    pub fn pose(&self, part: usize, playing: &Playing, opacity: f32) -> NodePose {
        let model = &self.parts[part].model;
        let nodes = model.nodes();
        let mut pose = nodes.rest_pose();
        let round = |clip: &Animation, time: f32| match clip.duration {
            length if length > 0.0 => time % length,
            _ => 0.0,
        };
        let before = playing.before.and_then(|(clip, time, share)| {
            let clip = self.clip(clip)?;
            Some((clip.sample(round(clip, time)).collect::<Vec<_>>(), share))
        });
        match (self.clip(playing.clip), before) {
            (Some(clip), None) => apply(model.nodes(), &mut pose, clip, round(clip, playing.time)),
            (Some(clip), Some((before, share))) => {
                for (at, now) in clip.sample(round(clip, playing.time)).enumerate() {
                    // Clips of one skeleton mostly have the same nodes in the same order.
                    let same = before.get(at).filter(|then| then.node == now.node);
                    let then = same.or_else(|| before.iter().find(|then| then.node == now.node));
                    let place = |of: Option<[f32; 3]>| of.map(Vec3::from);
                    let turn = |of: Option<[f32; 4]>| of.map(Quat::from_array);
                    let then_place = then.and_then(|then| place(then.translation));
                    let then_turn = then.and_then(|then| turn(then.rotation));
                    nodes.pose_node(
                        &mut pose,
                        now.node,
                        place(now.translation)
                            .map(|now| then_place.map_or(now, |then| then.lerp(now, share))),
                        turn(now.rotation)
                            .map(|now| then_turn.map_or(now, |then| then.slerp(now, share))),
                        Some(Vec3::splat(if now.mirrored { -1.0 } else { 1.0 })),
                    );
                }
            }
            _ => {}
        }
        nodes.solve(&mut pose);
        pose.set_opacity(opacity);
        pose
    }
}

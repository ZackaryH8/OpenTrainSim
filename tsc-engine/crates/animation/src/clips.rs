//! Animation clips playing on a model: which are running, and the pose they give each node.

use std::collections::HashMap;
use std::sync::Arc;

use assets::Animation;

/// What one node should look like, from an animation at some time.
#[derive(Debug, Clone, PartialEq)]
pub struct NodePose {
    pub node: String,
    pub translation: Option<[f32; 3]>,
    /// `[x, y, z, w]`.
    pub rotation: Option<[f32; 4]>,
    /// The node's scale is -1 on each axis; otherwise it is 1.
    pub mirrored: bool,
}

struct Clip {
    animation: Arc<Animation>,
    time: f32,
    /// Set since it was last [applied](Clips::apply).
    changed: bool,
    /// Set at some time since it was added.
    moved: bool,
    /// What `PlayAnim` asked for.
    playing: Option<Playing>,
}

#[derive(Clone, Copy)]
struct Playing {
    looped: bool,
    speed: f32,
}

/// The animations one object has, by name, each at its own time. Names are not case sensitive.
#[derive(Default)]
pub struct Clips {
    clips: HashMap<String, Clip>,
}

fn key(name: &str) -> String {
    name.to_lowercase()
}

impl Clips {
    pub fn add(&mut self, name: &str, animation: Arc<Animation>) {
        self.clips.insert(
            key(name),
            Clip {
                animation,
                time: 0.0,
                changed: false,
                moved: false,
                playing: None,
            },
        );
    }

    pub fn contains(&self, name: &str) -> bool {
        self.clips.contains_key(&key(name))
    }

    /// Seconds.
    pub fn length(&self, name: &str) -> Option<f32> {
        Some(self.clips.get(&key(name))?.animation.duration)
    }

    /// Seconds from the start.
    pub fn time(&self, name: &str) -> Option<f32> {
        Some(self.clips.get(&key(name))?.time)
    }

    /// `SetTime` from a script: the time is held between 0 and the length. Returns what did not
    /// fit: positive past the end, negative before the start, 0 within. `None` if there is no
    /// such animation.
    pub fn set_time(&mut self, name: &str, time: f32) -> Option<f32> {
        let clip = self.clips.get_mut(&key(name))?;
        Some(clip.move_to(time))
    }

    /// `AddTime` from a script: as [`set_time`](Self::set_time), from the time it is at.
    pub fn add_time(&mut self, name: &str, seconds: f32) -> Option<f32> {
        let clip = self.clips.get_mut(&key(name))?;
        let target = clip.time + seconds;
        Some(clip.move_to(target))
    }

    /// `Reset`: back to the start.
    pub fn reset(&mut self, name: &str) -> bool {
        self.clips.get_mut(&key(name)).is_some_and(|clip| {
            clip.time = 0.0;
            clip.changed = true;
            true
        })
    }

    /// The engine's own way to set a time: it wraps round past either end, so that the length
    /// is the end and anything beyond it starts again.
    pub fn set_wrapped(&mut self, name: &str, time: f32) {
        if let Some(clip) = self.clips.get_mut(&key(name)) {
            clip.time = wrap(time, clip.animation.duration);
            clip.changed = true;
        }
    }

    /// `PlayAnim` of a scenario object: it runs at `speed` times real time, round and round
    /// if `looped`, else to the end it is heading for.
    pub fn play(&mut self, name: &str, looped: bool, speed: f32) -> bool {
        let others = self.clips.values_mut();
        // One plays at a time.
        for clip in others {
            clip.playing = None;
        }
        self.clips
            .get_mut(&key(name))
            .map(|clip| clip.playing = Some(Playing { looped, speed }))
            .is_some()
    }

    /// `StopAnim`: stays where it is.
    pub fn stop(&mut self, name: &str) {
        if let Some(clip) = self.clips.get_mut(&key(name)) {
            clip.playing = None;
        }
    }

    /// Moves what [`play`](Self::play) started.
    pub fn advance(&mut self, seconds: f32) {
        for clip in self.clips.values_mut() {
            let Some(playing) = clip.playing else {
                continue;
            };
            let length = clip.animation.duration;
            clip.time += seconds * playing.speed;
            clip.changed = true;
            if playing.looped {
                clip.time = wrap(clip.time, length);
            } else if playing.speed > 0.0 && clip.time >= length {
                clip.time = length;
                clip.playing = None;
            } else if playing.speed < 0.0 && clip.time <= 0.0 {
                clip.time = 0.0;
                clip.playing = None;
            }
        }
    }

    /// The nodes that animations moved since the last call, in the order of the animations'
    /// names. Later animations win over earlier ones where they move the same node.
    pub fn apply(&mut self) -> Vec<NodePose> {
        let poses = self.pending();
        for clip in self.clips.values_mut() {
            clip.moved |= clip.changed;
            clip.changed = false;
        }
        poses
    }

    /// Has the next [`apply`](Self::apply) give every clip that has ever moved, for a model that
    /// has seen none of it.
    pub fn apply_again(&mut self) {
        for clip in self.clips.values_mut() {
            clip.changed |= clip.moved;
        }
    }

    /// What [`apply`](Self::apply) would give now, which it still will.
    pub fn pending(&self) -> Vec<NodePose> {
        let mut names: Vec<&String> = self
            .clips
            .iter()
            .filter(|(_, clip)| clip.changed)
            .map(|(name, _)| name)
            .collect();
        names.sort();
        names
            .into_iter()
            .flat_map(|name| {
                let clip = &self.clips[name];
                clip.animation
                    .sample(clip.time)
                    .map(|pose| NodePose {
                        node: pose.node.to_owned(),
                        translation: pose.translation,
                        rotation: pose.rotation,
                        mirrored: pose.mirrored,
                    })
                    .collect::<Vec<_>>()
            })
            .collect()
    }
}

impl Clip {
    fn move_to(&mut self, wanted: f32) -> f32 {
        let length = self.animation.duration;
        let (time, left_over) = if wanted < 0.0 {
            (0.0, wanted)
        } else if wanted > length {
            (length, wanted - length)
        } else {
            (wanted, 0.0)
        };
        self.time = time;
        self.changed = true;
        left_over
    }
}

/// Past the end it starts again, and past the start it comes in from the end; the length itself
/// is the end, not the start.
fn wrap(mut time: f32, length: f32) -> f32 {
    if length <= 0.0 {
        return 0.0;
    }
    if time > length {
        time -= length * ((time / length).ceil() - 1.0);
    }
    if time < 0.0 {
        time += length * (-time / length).ceil();
    }
    time.clamp(0.0, length)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clips(length: f32) -> Clips {
        let mut clips = Clips::default();
        clips.add(
            "Doors",
            Arc::new(Animation {
                name: "doors".to_owned(),
                duration: length,
                tracks: vec![assets::Track {
                    node: "door".to_owned(),
                    mirrored: false,
                    translations: vec![[0.0; 3], [1.0, 0.0, 0.0]],
                    rotations: vec![],
                }],
            }),
        );
        clips
    }

    #[test]
    fn script_times_report_what_did_not_fit() {
        let mut clips = clips(2.0);
        assert_eq!(clips.add_time("doors", 1.5), Some(0.0));
        assert_eq!(clips.add_time("DOORS", 1.0), Some(0.5));
        assert_eq!(clips.time("doors"), Some(2.0));
        assert_eq!(clips.add_time("doors", -3.0), Some(-1.0));
        assert_eq!(clips.time("doors"), Some(0.0));
        assert_eq!(clips.set_time("doors", 5.0), Some(3.0));
        assert_eq!(clips.set_time("doors", -2.0), Some(-2.0));
        assert_eq!(clips.add_time("nothing", 1.0), None);
    }

    #[test]
    fn the_engine_wraps_past_the_ends_but_keeps_the_end() {
        let mut clips = clips(2.0);
        clips.set_wrapped("doors", 2.0);
        assert_eq!(clips.time("doors"), Some(2.0));
        clips.set_wrapped("doors", 2.5);
        assert_eq!(clips.time("doors"), Some(0.5));
        clips.set_wrapped("doors", -0.5);
        assert_eq!(clips.time("doors"), Some(1.5));
    }

    #[test]
    fn apply_reports_each_change_once() {
        let mut clips = clips(1.0);
        assert!(clips.apply().is_empty());
        clips.set_time("doors", 1.0);
        let poses = clips.apply();
        assert_eq!(poses[0].node, "door");
        assert_eq!(poses[0].translation, Some([1.0, 0.0, 0.0]));
        assert!(clips.apply().is_empty());
        clips.apply_again();
        assert_eq!(clips.apply(), poses);
    }

    #[test]
    fn a_scenario_animation_plays_and_stops_at_its_end() {
        let mut clips = clips(1.0);
        assert!(clips.play("doors", false, 2.0));
        clips.advance(0.25);
        assert_eq!(clips.time("doors"), Some(0.5));
        clips.advance(0.5);
        assert_eq!(clips.time("doors"), Some(1.0));
        clips.advance(0.5);
        assert_eq!(clips.time("doors"), Some(1.0));
        assert!(clips.play("doors", true, 1.0));
        clips.advance(0.25);
        assert_eq!(clips.time("doors"), Some(0.25));
        clips.stop("doors");
        clips.advance(1.0);
        assert_eq!(clips.time("doors"), Some(0.25));
    }
}

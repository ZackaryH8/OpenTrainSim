//! What a vehicle holds: which child a script's call reaches, and what the call does to it
//! (spec: `lua-api/Call.md`).

use std::collections::HashMap;

use lua::Value;

use super::VehicleObject;
use crate::args::{b, flag, int, n, num, text};

/// An object in a vehicle's blueprint, or in one of those.
#[derive(Clone, Debug, PartialEq)]
pub struct Child {
    pub name: String,
    pub kind: ChildKind,
    /// How many objects it is in, inside the vehicle.
    pub depth: usize,
    /// Which entry of each blueprint's children leads to it, the vehicle's first.
    pub path: Vec<usize>,
    /// From the vehicle's origin, along its own axes.
    pub place: [f32; 3],
    /// What the blueprint gives a light, which its getters answer until a script sets it.
    pub light: Option<LightDefaults>,
}

/// A light's colour and range as its blueprint gives them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LightDefaults {
    pub colour: [f32; 3],
    pub range: f32,
}

/// What the state of the child at `index` is kept under: its name, and for a later child of the
/// same name and kind (ignoring case) a number after it, as a call by name stops at the first
/// that answers (spec: `lua-api/Call.md`).
fn key_at(children: &[Child], index: usize) -> String {
    let child = &children[index];
    let before = children[..index]
        .iter()
        .filter(|other| other.kind == child.kind && other.name.eq_ignore_ascii_case(&child.name))
        .count();
    match before {
        0 => child.name.clone(),
        _ => format!("{}\u{1}{before}", child.name),
    }
}

/// [`key_at`] for the child at `path`, for whoever draws or plays it. `name` if the vehicle's
/// children are not known.
pub fn child_key(children: Option<&[Child]>, path: &[usize], name: &str) -> String {
    children
        .and_then(|children| {
            let index = children.iter().position(|child| child.path == path)?;
            Some(key_at(children, index))
        })
        .unwrap_or_else(|| name.to_owned())
}

/// Which functions a child has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChildKind {
    Model,
    Light,
    Emitter,
    Sound,
}

impl ChildKind {
    /// What has this function. `None` if it is not one of a light, an emitter or a sound.
    fn with(func: &str) -> Option<Self> {
        Some(match func {
            "SetEmitterActive"
            | "GetEmitterActive"
            | "SetEmitterRate"
            | "GetEmitterRate"
            | "SetEmitterColour"
            | "GetEmitterColour"
            | "RestartEmitter"
            | "SetInitialVelocityMultiplier" => Self::Emitter,
            "Activate" | "SetColour" | "GetColour" | "SetRange" | "GetRange" | "SetUmbraAngle"
            | "GetUmbraAngle" | "SetPenumbraAngle" | "GetPenumbraAngle" => Self::Light,
            "SetParameter" => Self::Sound,
            _ => return None,
        })
    }
}

#[derive(Clone, Debug)]
pub struct Emitter {
    pub active: bool,
    pub rate: f32,
    pub colour: [f32; 4],
    pub restarts: u32,
    pub initial_velocity_multiplier: f32,
}

impl Default for Emitter {
    fn default() -> Self {
        Emitter {
            active: false,
            rate: 0.0,
            colour: [1.0; 4],
            restarts: 0,
            initial_velocity_multiplier: 1.0,
        }
    }
}

/// What scripts have done to a light. A value they have not set is `None`, and the light's
/// blueprint gives it.
#[derive(Clone, Debug, Default)]
pub struct Light {
    /// What `Activate` last set.
    pub active: Option<bool>,
    /// `Activate` was called since this was last cleared.
    pub written: bool,
    pub colour: Option<[f32; 3]>,
    pub range: Option<f32>,
    pub umbra: Option<f32>,
    pub penumbra: Option<f32>,
}

/// A child with a model of its own, such as a `CabChild`: what a script does to
/// `Call("CabChild:...")` stays on it.
#[derive(Default)]
pub struct ModelPart {
    /// Node visibility set by `ActivateNode`.
    pub nodes: HashMap<String, bool>,
    /// Its blueprint's animations.
    pub clips: animation::Clips,
    /// Switched off with `ActivateEntity`.
    pub inactive: bool,
}

impl VehicleObject {
    /// The keys of the children that a call to `target` tries, in order.
    fn reached(&self, target: &str, kind: Option<ChildKind>) -> Vec<String> {
        let Some(children) = &self.children else {
            return (target != "*")
                .then(|| target.to_owned())
                .into_iter()
                .collect();
        };
        (children.iter().enumerate())
            .filter(|(_, child)| target == "*" || child.name == target)
            .filter(|(_, child)| kind.is_none_or(|kind| child.kind == kind))
            .map(|(index, _)| key_at(children, index))
            .collect()
    }

    /// `place`, along the vehicle's axes from its origin, as scripts are given positions
    /// (spec: `lua-api/getNearPosition.md`).
    pub(super) fn near(&self, place: [f32; 3]) -> Vec<Value> {
        let [x, height, z] = std::array::from_fn(|i| {
            let along = (self.axes.iter().zip(place)).map(|(axis, metres)| axis[i] * metres);
            self.position[i] + f64::from(along.sum::<f32>())
        });
        [x - self.origin[0], height, z - self.origin[1]]
            .map(|metres| n(metres as f32))
            .into()
    }

    /// `ActivateEntity` on the vehicle ("" or "*", as it is the first to answer) or a child. What
    /// is in it goes along, but not what is in a part that was that way already
    /// (spec: `lua-api/ActivateEntity.md`).
    pub(super) fn activate(&mut self, target: &str, active: bool) {
        let children = self.children.clone();
        let (inside, base) = if target.is_empty() || target == "*" {
            if self.inactive != active {
                return;
            }
            self.inactive = !active;
            let Some(children) = &children else {
                let parts = self.parts.values_mut();
                return parts.for_each(|part| part.inactive = !active);
            };
            (&children[..], None)
        } else if let Some(children) = &children {
            let Some(at) = children.iter().position(|child| child.name == target) else {
                return;
            };
            (&children[at..], Some(children[at].depth))
        } else {
            if let Some(part) = self.parts.get_mut(&target.to_ascii_lowercase()) {
                part.inactive = !active;
            }
            return;
        };
        let all = children.as_deref().unwrap_or_default();
        let first = all.len() - inside.len();
        let mut settled = None;
        for (index, child) in inside.iter().enumerate() {
            if index > 0 && base.is_some_and(|base| child.depth <= base) {
                break;
            }
            if settled.is_some_and(|depth| child.depth > depth) {
                continue;
            }
            settled = None;
            let part = (child.kind == ChildKind::Model).then(|| {
                let key = key_at(all, first + index);
                self.parts.entry(key.to_ascii_lowercase())
            });
            if let Some(part) = part.map(|part| part.or_default()) {
                if part.inactive != active {
                    settled = Some(child.depth);
                }
                part.inactive = !active;
            }
        }
    }

    /// A call to `target`, a child's name or "*", that the vehicle has not answered itself.
    pub(super) fn call_child(
        &mut self,
        target: &str,
        func: &str,
        a: &[Value],
    ) -> Option<Vec<Value>> {
        // Every object has a place. Scripts test whether a child exists by whether it answers.
        if func == "getNearPosition" {
            let Some(children) = &self.children else {
                return Some(self.near([0.0; 3]));
            };
            let index = children.iter().position(|child| child.name == target)?;
            let moved = self.moved_places.get(&index);
            return Some(self.near(*moved.unwrap_or(&children[index].place)));
        }
        let Some(kind) = ChildKind::with(func) else {
            let models = self.reached(target, Some(ChildKind::Model)).into_iter();
            return { models }.find_map(|name| self.call_model(Some(&name), func, a));
        };
        let name = self.reached(target, Some(kind)).into_iter().next()?;
        match kind {
            ChildKind::Emitter => self.emitters.entry(name).or_default().call(func, a),
            ChildKind::Light => {
                // The key of the first of a name is the name itself.
                let defaults = self.children.as_ref().and_then(|children| {
                    (0..children.len())
                        .find(|&i| children[i].kind == kind && key_at(children, i) == name)
                        .and_then(|i| children[i].light)
                });
                self.lights.entry(name).or_default().call(func, a, defaults)
            }
            ChildKind::Sound => {
                self.set_sound_parameter(name, text(a, 0)?, num(a, 1)?);
                Some(vec![])
            }
            ChildKind::Model => None,
        }
    }

    /// A call to the model of a child, or to the vehicle's own. An animation it does not have is
    /// no answer, and the call goes on to the next.
    pub(super) fn call_model(
        &mut self,
        child: Option<&str>,
        func: &str,
        a: &[Value],
    ) -> Option<Vec<Value>> {
        let (nodes, clips) = match child {
            Some(name) => {
                let part = self.parts.entry(name.to_ascii_lowercase()).or_default();
                (&mut part.nodes, &mut part.clips)
            }
            None => (&mut self.nodes, &mut self.clips),
        };
        Some(match func {
            "ActivateNode" => {
                nodes.insert(text(a, 0)?, flag(a, 1));
                vec![]
            }
            "SetText" => {
                // SetText(text, set): `set` is the node's index; one text per call, kept by index
                let t = text(a, 0)?;
                self.texts.insert(
                    (child.unwrap_or_default().to_owned(), int(a, 1).unwrap_or(0)),
                    t,
                );
                vec![]
            }
            // The result is what did not fit: past the end positive, before the start negative.
            "AddTime" => vec![n(clips.add_time(&text(a, 0)?, num(a, 1)?)?)],
            "AddAnimTime" => {
                let left_over = clips.add_time(&text(a, 0)?, num(a, 1)?);
                vec![n(left_over.unwrap_or(0.0))]
            }
            "SetTime" => vec![n(clips.set_time(&text(a, 0)?, num(a, 1)?)?)],
            "SetAnimTime" => {
                // Held between 0 and the length, with nothing returned.
                let (name, time) = (text(a, 0)?, num(a, 1)?);
                clips.set_time(&name, time);
                vec![]
            }
            "Reset" => clips.reset(&text(a, 0)?).then(Vec::new)?,
            "ResetAnim" => {
                clips.reset(&text(a, 0)?);
                vec![]
            }
            "PlayAnim" => {
                clips.play(&text(a, 0)?, flag(a, 1), num(a, 2).unwrap_or(1.0));
                vec![]
            }
            "StopAnim" => {
                clips.stop(&text(a, 0)?);
                vec![]
            }
            "GetAnimTime" => vec![n(clips.time(&text(a, 0)?).unwrap_or(0.0))],
            "GetAnimLength" => vec![n(clips.length(&text(a, 0)?).unwrap_or(0.0))],
            _ => return None,
        })
    }
}

impl Emitter {
    fn call(&mut self, func: &str, a: &[Value]) -> Option<Vec<Value>> {
        match func {
            "SetEmitterActive" => self.active = flag(a, 0),
            "GetEmitterActive" => return Some(vec![b(self.active)]),
            "SetEmitterRate" => self.rate = num(a, 0)?,
            "GetEmitterRate" => return Some(vec![n(self.rate)]),
            "SetEmitterColour" => {
                self.colour = [num(a, 0)?, num(a, 1)?, num(a, 2)?, num(a, 3).unwrap_or(1.0)];
            }
            "GetEmitterColour" => return Some(self.colour.map(n).into()),
            "RestartEmitter" => self.restarts += 1,
            "SetInitialVelocityMultiplier" => self.initial_velocity_multiplier = num(a, 0)?,
            _ => return None,
        }
        Some(vec![])
    }
}

impl Light {
    /// `defaults` is what the blueprint gives, if the vehicle knows its children.
    fn call(
        &mut self,
        func: &str,
        a: &[Value],
        defaults: Option<LightDefaults>,
    ) -> Option<Vec<Value>> {
        match func {
            "Activate" => {
                self.active = Some(flag(a, 0));
                self.written = true;
            }
            "SetColour" => self.colour = Some([num(a, 0)?, num(a, 1)?, num(a, 2)?]),
            "GetColour" => {
                let colour = self.colour.or(defaults.map(|d| d.colour));
                return Some(colour.unwrap_or([1.0; 3]).map(n).into());
            }
            "SetRange" => self.range = Some(num(a, 0)?),
            "GetRange" => {
                let range = self.range.or(defaults.map(|d| d.range));
                return Some(vec![n(range.unwrap_or(10.0))]);
            }
            "SetUmbraAngle" => self.umbra = Some(num(a, 0)?),
            "GetUmbraAngle" => return Some(vec![n(self.umbra.unwrap_or(0.0))]),
            "SetPenumbraAngle" => self.penumbra = Some(num(a, 0)?),
            "GetPenumbraAngle" => return Some(vec![n(self.penumbra.unwrap_or(0.0))]),
            _ => return None,
        }
        Some(vec![])
    }
}

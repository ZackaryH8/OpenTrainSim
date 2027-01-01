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
    /// The emission rate an emitter's blueprint gives it, which `GetEmitterRate` answers until
    /// a script sets one.
    pub emitter_rate: Option<f32>,
}

/// A light's colour, range and cone as its blueprint gives them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LightDefaults {
    pub colour: [f32; 3],
    pub range: f32,
    /// It is lit at night only (`DayNightCycle`).
    pub day_night: bool,
    /// A spot light's `Phi` and `Theta` in degrees. `None` for a point light, which does not
    /// have the functions for them.
    pub cone: Option<[f32; 2]>,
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
            // As its constructor leaves it (0x180b546c0).
            active: true,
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
    /// It no longer follows the night, whatever its blueprint says.
    pub settled: bool,
    /// It has been told to shine or not since `ActivateEntity` switched it off, and does so all
    /// the same. Only its glare stays away.
    pub awake: bool,
    /// The whole vehicle was switched on again, and the light, one of its own, with it. Whoever
    /// runs the head and tail lights takes it back.
    pub with_vehicle: bool,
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

/// Where a vehicle's children are while animations move the nodes that some stand on
/// (spec: `lua-api/getNearPosition.md`). The game moves them as part of the change of animation,
/// so a script finds them at the new place at once.
pub trait Follower {
    /// Takes in what has changed in the clips of the vehicle's own model and of its parts.
    fn settle(&mut self, own: &animation::Clips, parts: &HashMap<String, ModelPart>);

    /// From the child at this place in [`VehicleObject::children`] to the vehicle, by columns.
    fn matrix(&self, child: usize) -> [[f32; 4]; 4];
}

impl VehicleObject {
    /// The keys of the children that a call of `func` to `target` tries, in order.
    fn reached(&self, target: &str, kind: Option<ChildKind>, func: &str) -> Vec<String> {
        let Some(children) = &self.children else {
            return (target != "*")
                .then(|| target.to_owned())
                .into_iter()
                .collect();
        };
        (children.iter().enumerate())
            .filter(|(_, child)| target == "*" || child.name == target)
            .filter(|(_, child)| kind.is_none_or(|kind| child.kind == kind))
            .filter(|(_, child)| {
                !func.ends_with("mbraAngle") || child.light.is_none_or(|light| light.cone.is_some())
            })
            .map(|(index, _)| key_at(children, index))
            .collect()
    }

    /// The child of this kind whose state is kept under `key`.
    fn child_with(&self, kind: ChildKind, key: &str) -> Option<&Child> {
        let children = self.children.as_deref()?;
        let index = (0..children.len())
            .find(|&index| children[index].kind == kind && key_at(children, index) == key)?;
        Some(&children[index])
    }

    /// Moves the children that stand on nodes to where the animations have those now. To be done
    /// before what the animations changed is taken from them.
    pub fn settle(&mut self) {
        if let Some(follower) = &mut self.follower {
            follower.settle(&self.clips, &self.parts);
        }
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
    /// is in it goes along, but not what is in an object that was that way already
    /// (spec: `lua-api/ActivateEntity.md`).
    pub(super) fn activate(&mut self, target: &str, active: bool) {
        let children = self.children.clone();
        let (from, base) = if target.is_empty() || target == "*" {
            if self.inactive != active {
                return;
            }
            self.inactive = !active;
            if children.is_none() {
                let parts = self.parts.values_mut();
                return parts.for_each(|part| part.inactive = !active);
            }
            (0, None)
        } else if let Some(children) = &children {
            let Some(at) = children.iter().position(|child| child.name == target) else {
                return;
            };
            (at, Some(children[at].depth))
        } else {
            if let Some(part) = self.parts.get_mut(&target.to_ascii_lowercase()) {
                part.inactive = !active;
            }
            return;
        };
        let Some(children) = &children else { return };
        let mut settled = None;
        for (index, child) in children.iter().enumerate().skip(from) {
            if index > from && base.is_some_and(|base| child.depth <= base) {
                break;
            }
            if settled.is_some_and(|depth| child.depth > depth) {
                continue;
            }
            settled = None;
            let changed = if active {
                self.switched_off.remove(&index)
            } else {
                self.switched_off.insert(index)
            };
            if !changed {
                settled = Some(child.depth);
                continue;
            }
            match child.kind {
                ChildKind::Model => {
                    let key = key_at(children, index).to_ascii_lowercase();
                    self.parts.entry(key).or_default().inactive = !active;
                }
                ChildKind::Light => {
                    let light = self.lights.entry(key_at(children, index)).or_default();
                    light.awake = false;
                    if active {
                        let by_night = child.light.is_some_and(|light| light.day_night);
                        light.relight(by_night, self.state.night);
                        light.with_vehicle = base.is_none() && child.depth == 0;
                    }
                }
                ChildKind::Emitter | ChildKind::Sound => {}
            }
        }
    }

    /// Whether `ActivateEntity` has switched off the child at `path` ([`Child::path`]). An empty
    /// path is the vehicle itself. A child can be on inside a vehicle that is off.
    pub fn is_off(&self, path: &[usize]) -> bool {
        let children = self.children.as_deref().filter(|_| !path.is_empty());
        let at = children.and_then(|list| list.iter().position(|child| child.path == path));
        at.map_or(self.inactive, |at| self.switched_off.contains(&at))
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
            let at_rest = children[index].place;
            self.settle();
            let moved = self.follower.as_ref().map(|follower| {
                let [x, y, z, _] = follower.matrix(index)[3];
                [x, y, z]
            });
            return Some(self.near(moved.unwrap_or(at_rest)));
        }
        let Some(kind) = ChildKind::with(func) else {
            let models = self
                .reached(target, Some(ChildKind::Model), func)
                .into_iter();
            return { models }.find_map(|name| self.call_model(Some(&name), func, a));
        };
        let name = self.reached(target, Some(kind), func).into_iter().next()?;
        match kind {
            ChildKind::Emitter => {
                let rate = self.child_with(kind, &name).map(|child| child.emitter_rate);
                let emitter = self.emitters.entry(name).or_insert_with(|| Emitter {
                    rate: rate.flatten().unwrap_or(0.0),
                    ..Emitter::default()
                });
                emitter.call(func, a)
            }
            ChildKind::Light => {
                let defaults = self.child_with(kind, &name).and_then(|child| child.light);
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
    /// Switched on again with `ActivateEntity`, whatever `Activate` said before. One that still
    /// followed the night, as its blueprint has it (`by_night`), is lit if it is `night` now, and
    /// then stays as it is: the game does not put it back on the list of those it checks
    /// (`cPointLightComponent::Activate` 0x1809bc5c0).
    pub fn relight(&mut self, by_night: bool, night: bool) {
        self.active = Some(self.settled || !by_night || night);
        self.settled = true;
        self.written = false;
    }

    /// What a script's `func` does to it and answers. `None` if lights have no such function, or
    /// an argument is no number. `defaults` is what the blueprint gives, if that is known.
    pub fn call(
        &mut self,
        func: &str,
        a: &[Value],
        defaults: Option<LightDefaults>,
    ) -> Option<Vec<Value>> {
        let cone = defaults.and_then(|light| light.cone);
        match func {
            "Activate" => {
                self.active = Some(flag(a, 0));
                (self.written, self.settled, self.awake) = (true, true, true);
                self.with_vehicle = false;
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
            "GetUmbraAngle" => {
                let umbra = self.umbra.or(cone.map(|cone| cone[0]));
                return Some(vec![n(umbra.unwrap_or(0.0))]);
            }
            "SetPenumbraAngle" => self.penumbra = Some(num(a, 0)?),
            "GetPenumbraAngle" => {
                let penumbra = self.penumbra.or(cone.map(|cone| cone[1]));
                return Some(vec![n(penumbra.unwrap_or(0.0))]);
            }
            _ => return None,
        }
        Some(vec![])
    }
}

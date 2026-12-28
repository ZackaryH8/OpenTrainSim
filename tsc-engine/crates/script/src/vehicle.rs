//! The stock rail vehicle: what `Call("Fn", ...)` reaches from an engine, coach or wagon script.
//!
//! Inputs from the simulation are plain fields ([`VehicleState`]); what scripts set (nodes,
//! emitters, lights, text, failures ...) is kept here for the renderer and physics to read.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use controls::ControlSet;
use lua::{LResult, Value};
use saves::Archive;

use crate::args::{b, flag, int, n, num, s, text};
use crate::object::{Callback, Event, Object};
use crate::track::{NextLimit, SignalsNear, TrackProfile};

/// What the simulation tells a vehicle's scripts. Set it every frame.
#[derive(Clone, Debug, Default)]
pub struct VehicleState {
    /// m/s, signed by the way the vehicle faces.
    pub speed: f32,
    /// m/s², of the consist.
    pub acceleration: f32,
    /// Force in use over the blueprint maximum, signed like `speed`.
    pub tractive_effort: f32,
    /// Percent; negative when the consist's front points uphill (spec: GetGradient).
    pub gradient: f32,
    /// Blueprint units (tonnes).
    pub total_mass: f32,
    pub consist_mass: f32,
    pub consist_length: f32,
    /// 0 special, 1 light engine, 2 express passenger ... 10 international.
    pub consist_type: i32,
    pub is_player: bool,
    pub is_engine: bool,
    pub is_dead: bool,
    pub has_key: bool,
    pub in_tunnel: bool,
    pub near_camera: bool,
    /// m/s; `None` when no limit applies.
    pub track_speed_limit: Option<f32>,
    pub signal_speed_limit: Option<f32>,
    pub fuel_level: f32,
    pub fuel_capacity: f32,
    pub tender_water_capacity: f32,
    pub tender_water: f32,
    pub firebox_mass: f32,
    /// The line, shared by the vehicles of a train, and where this one is on it: the distances
    /// ([`TrackProfile`]) of its own front and rear.
    pub track: Option<Rc<TrackProfile>>,
    /// The signals on the line that show warning or stop.
    pub signals: Rc<SignalsNear>,
    pub front: f32,
    pub rear: f32,
}

impl VehicleState {
    /// +1 if the vehicle faces the way the profile's distances grow.
    fn facing(&self) -> f32 {
        if self.front >= self.rear { 1.0 } else { -1.0 }
    }

    /// Where a search starts and which way it goes: from the front forwards, or from the rear
    /// backwards (`backwards` true), in the vehicle's own terms.
    fn end_of_vehicle(&self, backwards: bool) -> (f32, f32) {
        if backwards {
            (self.rear, -self.facing())
        } else {
            (self.front, self.facing())
        }
    }

    /// The bend at a place on the profile, positive to the vehicle's right.
    fn bend(&self, at: f32) -> f32 {
        self.track
            .as_ref()
            .map_or(0.0, |track| track.curvature_at(at) * self.facing())
    }

    /// `GetCurvatureAhead`'s place: in front of the front, or, from 0 down, behind the rear.
    fn displaced(&self, ahead: f32) -> f32 {
        let from = if ahead > 0.0 { self.front } else { self.rear };
        from + self.facing() * ahead
    }
}

/// What `CheckOverspeed` takes for the limit where the track has none, m/s.
const NO_LIMIT: f32 = 100.0;

/// The optional arguments of the `GetNext...` searches: direction (0 forwards), nearest and
/// furthest distance.
fn search_range(a: &[Value]) -> (bool, f32, f32) {
    let backwards = num(a, 0).is_some_and(|way| way != 0.0);
    let min = num(a, 1).unwrap_or(0.0);
    let max = num(a, 2).map_or(10_000.0, |max| max.max(min));
    (backwards, min, max)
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

pub struct VehicleObject {
    pub controls: ControlSet,
    pub state: VehicleState,
    /// Controls the player may not touch (`LockControl`); scripts still can.
    locked: HashSet<String>,
    /// Node visibility set by `ActivateNode` (absent = never set).
    pub nodes: HashMap<String, bool>,
    /// `SetText` per child model and texture set (0 = primary, 1 = secondary).
    pub texts: HashMap<(String, i32), String>,
    /// The animations of the vehicle's model, which scripts move (`AddTime`, `SetTime`, `Reset`
    /// and, on scenario objects, `PlayAnim` and the rest).
    pub clips: animation::Clips,
    /// The children that have their own nodes and animations, by name in lower case. Whoever
    /// draws them adds them before the scripts start.
    pub parts: HashMap<String, ModelPart>,
    pub emitters: HashMap<String, Emitter>,
    pub lights: HashMap<String, Light>,
    pub wiper_pairs: i32,
    wipers: HashMap<(i32, i32), f32>,
    /// `SetFailureValue` / `SetBrakeFailureValue`.
    pub failures: HashMap<String, f32>,
    /// `SetPowerProportion(index, value)`.
    pub power_proportion: HashMap<i32, f32>,
    pub rv_number: String,
    /// The names of the blueprint's children, in lower case. `None` if not known, and then
    /// every name is taken to exist.
    pub child_names: Option<HashSet<String>>,
    pub position: [f32; 3],
    /// Controls a script has given a value other than 0 (`SetControlValue` /
    /// `SetControlTargetValue`), so the host can tell which levers a script drives.
    pub driven_by_script: HashSet<String>,
    /// Parameters set on sound components (`SetParameter`), by child and name.
    pub sound_parameters: HashMap<(String, String), f32>,
    /// Switched off with `ActivateEntity`: not drawn, and its scripts are not updated.
    pub inactive: bool,
    /// `CheckOverspeed` has put the emergency brake on. Whoever scores the drive takes it back.
    pub stopped_for_speed: bool,
    events: Vec<Event>,
}

impl VehicleObject {
    pub fn new(controls: ControlSet) -> VehicleObject {
        VehicleObject {
            controls,
            state: VehicleState::default(),
            locked: HashSet::new(),
            nodes: HashMap::new(),
            texts: HashMap::new(),
            clips: animation::Clips::default(),
            parts: HashMap::new(),
            emitters: HashMap::new(),
            lights: HashMap::new(),
            wiper_pairs: 0,
            wipers: HashMap::new(),
            failures: HashMap::new(),
            power_proportion: HashMap::new(),
            rv_number: String::new(),
            child_names: None,
            position: [0.0; 3],
            driven_by_script: HashSet::new(),
            sound_parameters: HashMap::new(),
            inactive: false,
            stopped_for_speed: false,
            events: Vec::new(),
        }
    }

    pub fn into_ref(self) -> Rc<RefCell<VehicleObject>> {
        Rc::new(RefCell::new(self))
    }

    /// Saves the vehicle's controls and what scripts have done to them, or puts them back. What
    /// scripts show on the vehicle they show again as they start.
    pub fn keep(&mut self, archive: &mut Archive) {
        self.controls.keep(archive);
        let mut locked: Vec<_> = self.locked.drain().collect();
        locked.sort();
        archive.values("locked", &mut locked);
        self.locked.extend(locked);
        let mut wipers: Vec<_> = self.wipers.drain().collect();
        wipers.sort_by_key(|(which, _)| *which);
        archive.list("wipers", &mut wipers, Default::default, |archive, wiper| {
            let ((pair, blade), value) = wiper;
            archive.value("pair", pair);
            archive.value("blade", blade);
            archive.value("value", value);
        });
        self.wipers.extend(wipers);
        archive.table("failures", &mut self.failures);
        archive.table("power-proportion", &mut self.power_proportion);
    }

    /// Whether the player may move this control right now.
    pub fn player_may_use(&self, name: &str) -> bool {
        !self.locked.contains(name)
    }

    fn children<'a, T>(map: &'a mut HashMap<String, T>, child: &str) -> Vec<&'a mut T>
    where
        T: Default,
    {
        if child == "*" {
            return map.values_mut().collect();
        }
        vec![map.entry(child.to_string()).or_default()]
    }

    fn control(&self, a: &[Value]) -> Option<String> {
        let name = text(a, 0)?;
        self.controls.exists(&name).then_some(name)
    }

    fn call_control(&mut self, func: &str, a: &[Value]) -> Option<Vec<Value>> {
        Some(match func {
            "GetControlValue" => self
                .control(a)
                .and_then(|c| self.controls.value(&c))
                .map(|v| vec![n(v)])
                .unwrap_or_default(),
            "GetControlTargetValue" => {
                let c = self.control(a);
                c.and_then(|c| self.controls.target(&c).or_else(|| self.controls.value(&c)))
                    .map(|v| vec![n(v)])
                    .unwrap_or_default()
            }
            "GetControlMinimum" => self
                .control(a)
                .and_then(|c| self.controls.minimum(&c))
                .map(|v| vec![n(v)])
                .unwrap_or_default(),
            "GetControlMaximum" => self
                .control(a)
                .and_then(|c| self.controls.maximum(&c))
                .map(|v| vec![n(v)])
                .unwrap_or_default(),
            "ControlExists" => vec![b(self.control(a).is_some())],
            // Sets at once, limited to the range. A lever on its way keeps its target: a script that
            // answers `OnControlValueChange` with this is how the lever moves at all (spec rule 6).
            "SetControlValue" => {
                if let (Some(c), Some(v)) = (self.control(a), num(a, 2)) {
                    if v != 0.0 {
                        self.driven_by_script.insert(c.clone());
                    }
                    self.controls.apply(&c, v);
                }
                vec![]
            }
            "SetControlTargetValue" => {
                if let (Some(c), Some(v)) = (self.control(a), num(a, 2)) {
                    if v != 0.0 {
                        self.driven_by_script.insert(c.clone());
                    }
                    self.controls.set_target(&c, v);
                }
                vec![]
            }
            "LockControl" => {
                if let Some(c) = text(a, 0) {
                    if flag(a, 2) {
                        self.locked.insert(c);
                    } else {
                        self.locked.remove(&c);
                    }
                }
                vec![]
            }
            "IsControlLocked" => self
                .control(a)
                .map(|c| vec![b(self.locked.contains(&c))])
                .unwrap_or_default(),
            "GetWiperPairCount" => vec![n(self.wiper_pairs as f32)],
            "GetWiperValue" => vec![n(*self
                .wipers
                .get(&(int(a, 0)?, int(a, 1)?))
                .unwrap_or(&0.0))],
            "SetWiperValue" => {
                self.wipers.insert((int(a, 0)?, int(a, 1)?), num(a, 2)?);
                vec![]
            }
            _ => return None,
        })
    }

    fn call_vehicle(&mut self, func: &str, a: &[Value]) -> Option<Vec<Value>> {
        let st = &self.state;
        Some(match func {
            "GetSpeed" => vec![n(st.speed)],
            "GetAcceleration" => vec![n(st.acceleration)],
            "GetTractiveEffort" => vec![n(if st.is_engine {
                st.tractive_effort
            } else {
                0.0
            })],
            "GetGradient" => vec![n(st.gradient)],
            "GetCurvature" => vec![n(st.bend(st.front))],
            "GetCurvatureAhead" => vec![n(st.bend(st.displaced(num(a, 0).unwrap_or(0.0))))],
            "GetTotalMass" => vec![n(st.total_mass)],
            "GetConsistTotalMass" => vec![n(st.consist_mass)],
            "GetConsistLength" => vec![n(st.consist_length)],
            "GetConsistType" => vec![n(st.consist_type as f32)],
            "GetIsPlayer" => vec![b(st.is_player)],
            "GetIsDeadEngine" => vec![b(st.is_dead)],
            "GetIsEngineWithKey" => vec![b(st.has_key)],
            "GetIsInTunnel" => vec![b(st.in_tunnel)],
            "GetIsNearCamera" => vec![b(st.near_camera)],
            "GetFuelLevel" => vec![n(st.fuel_level), n(st.fuel_capacity)],
            "GetTenderWaterCapacity" => vec![n(st.tender_water_capacity)],
            "GetTenderWaterCurrent" => vec![n(st.tender_water)],
            "GetFireboxMass" => vec![n(st.firebox_mass)],
            "AddTenderWater" => {
                let cap = self.state.tender_water_capacity;
                let w = (self.state.tender_water + num(a, 0)?).clamp(0.0, cap.max(0.0));
                self.state.tender_water = w;
                vec![]
            }
            "GetRVNumber" => vec![s(&self.rv_number)],
            "SetRVNumber" => {
                self.rv_number = text(a, 0)?;
                vec![]
            }
            // The second result is the signal limit and only comes with component 1; with no limit
            // every result stays at `f32::MAX` (spec: GetCurrentSpeedLimit). The combined value is
            // the lowest of all the limits the vehicle is under.
            "GetCurrentSpeedLimit" => {
                let none = f32::MAX;
                let (t, g) = (
                    st.track_speed_limit.unwrap_or(none),
                    st.signal_speed_limit.unwrap_or(none),
                );
                if int(a, 0).unwrap_or(0) == 1 {
                    vec![n(t), n(g)]
                } else {
                    vec![n(t.min(g))]
                }
            }
            "GetNextSpeedLimit" => {
                let (way, min, max) = search_range(a);
                let (from, way) = st.end_of_vehicle(way);
                let found = st.track.as_ref().map_or(NextLimit::Nothing, |track| {
                    track.next_limit(&st.signals, from, way, min, max)
                });
                // Type, limit, distance.
                let (kind, limit, distance) = match found {
                    NextLimit::Change { limit, distance } => (1.0, limit, distance),
                    NextLimit::Sign { limit, distance } => (2.0, limit, distance),
                    NextLimit::Signal { limit, distance } => (3.0, limit, distance),
                    NextLimit::End { distance } => (0.0, 0.0, distance),
                    NextLimit::Nothing => (-1.0, 0.0, max),
                };
                vec![n(kind), n(limit), n(distance)]
            }
            // Result, state, distance, 2D map pro state.
            "GetNextRestrictiveSignal" => {
                let (way, min, max) = search_range(a);
                let (from, way) = st.end_of_vehicle(way);
                let end = st.track.as_ref().and_then(|track| track.end(from, way));
                let found = st.signals.next(from, way, min, max);
                let (kind, state, distance, pro) = match (found, end) {
                    (Some((signal, distance)), _) => {
                        (1.0, signal.state, distance, signal.map_pro_state)
                    }
                    (None, Some(end)) if end < max => (0.0, -1, end, -1),
                    _ => (-1.0, -1, max, -1),
                };
                vec![n(kind), n(state as f32), n(distance), n(pro as f32)]
            }
            "SetPowerProportion" => {
                self.power_proportion.insert(int(a, 0)?, num(a, 1)?);
                vec![]
            }
            "SetBrakeFailureValue" => {
                let key = text(a, 0)?;
                self.failures.insert(key, num(a, 1)?);
                vec![]
            }
            // (component, name, value): for sub-components, which the game never makes, so the
            // value is only kept.
            "SetFailureValue" => {
                let key = text(a, 1)?;
                self.failures.insert(key, num(a, 2)?);
                vec![]
            }
            "getNearPosition" => vec![
                n(self.position[0]),
                n(self.position[1]),
                n(self.position[2]),
            ],
            "setNearPosition" => {
                self.position = [num(a, 0)?, num(a, 1)?, num(a, 2)?];
                vec![]
            }
            // For engine simulations. Going backwards never counts (`cEngine::CheckOverspeed`).
            "CheckOverspeed" => {
                let limit = st.track_speed_limit.unwrap_or(NO_LIMIT);
                let button = self.controls.value("EmergencyBrake");
                if st.speed > limit && button.is_some_and(|button| button < 0.1) {
                    self.controls.set_value("EmergencyBrake", 1.0);
                    self.stopped_for_speed = true;
                }
                vec![]
            }
            _ => return None,
        })
    }

    /// `ActivateEntity` on the vehicle (""), a child by name, or all of them ("*").
    fn activate(&mut self, child: &str, active: bool) {
        if child.is_empty() || child == "*" {
            self.inactive = !active;
        }
        if child == "*" {
            self.parts
                .values_mut()
                .for_each(|part| part.inactive = !active);
        } else if let Some(part) = self.parts.get_mut(&child.to_ascii_lowercase()) {
            part.inactive = !active;
        }
    }

    fn call_model(&mut self, child: &str, func: &str, a: &[Value]) -> Option<Vec<Value>> {
        let (nodes, clips) = match self.parts.get_mut(&child.to_ascii_lowercase()) {
            Some(part) => (&mut part.nodes, &mut part.clips),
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
                self.texts
                    .insert((child.to_owned(), int(a, 1).unwrap_or(0)), t);
                vec![]
            }
            // The result is what did not fit: past the end positive, before the start negative.
            "AddTime" | "AddAnimTime" => {
                let left_over = clips.add_time(&text(a, 0)?, num(a, 1)?);
                vec![n(left_over.unwrap_or(0.0))]
            }
            "SetTime" => {
                let left_over = clips.set_time(&text(a, 0)?, num(a, 1)?);
                vec![n(left_over.unwrap_or(0.0))]
            }
            "SetAnimTime" => {
                // Held between 0 and the length, with nothing returned.
                let (name, time) = (text(a, 0)?, num(a, 1)?);
                clips.set_time(&name, time);
                vec![]
            }
            "Reset" | "ResetAnim" => {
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

    fn call_child(&mut self, child: &str, func: &str, a: &[Value]) -> Option<Vec<Value>> {
        Some(match func {
            // Some scripts query a named cab node for its position. Until model-node transforms
            // are wired into scripts, use the vehicle's current position; the 156 uses only the
            // height delta to determine the gradient direction (Q30).
            // Scripts test whether a child exists by whether it answers this.
            "getNearPosition" => {
                let known = child == "*"
                    || (self.child_names.as_ref())
                        .is_none_or(|names| names.contains(&child.to_ascii_lowercase()));
                if known {
                    self.position.iter().copied().map(n).collect()
                } else {
                    vec![]
                }
            }
            "SetEmitterActive" => {
                let v = flag(a, 0);
                Self::children(&mut self.emitters, child)
                    .into_iter()
                    .for_each(|e| e.active = v);
                vec![]
            }
            "GetEmitterActive" => vec![b(self.emitters.get(child).is_some_and(|e| e.active))],
            "SetEmitterRate" => {
                let v = num(a, 0)?;
                Self::children(&mut self.emitters, child)
                    .into_iter()
                    .for_each(|e| e.rate = v);
                vec![]
            }
            "GetEmitterRate" => vec![n(self.emitters.get(child).map_or(0.0, |e| e.rate))],
            "SetEmitterColour" => {
                let c = [num(a, 0)?, num(a, 1)?, num(a, 2)?, num(a, 3).unwrap_or(1.0)];
                Self::children(&mut self.emitters, child)
                    .into_iter()
                    .for_each(|e| e.colour = c);
                vec![]
            }
            "GetEmitterColour" => {
                let c = self.emitters.get(child).map_or([1.0; 4], |e| e.colour);
                c.iter().map(|v| n(*v)).collect()
            }
            "RestartEmitter" => {
                Self::children(&mut self.emitters, child)
                    .into_iter()
                    .for_each(|e| e.restarts += 1);
                vec![]
            }
            "SetInitialVelocityMultiplier" => {
                let v = num(a, 0)?;
                Self::children(&mut self.emitters, child)
                    .into_iter()
                    .for_each(|e| e.initial_velocity_multiplier = v);
                vec![]
            }
            "Activate" => {
                let v = flag(a, 0);
                Self::children(&mut self.lights, child)
                    .into_iter()
                    .for_each(|l| {
                        l.active = Some(v);
                        l.written = true;
                    });
                vec![]
            }
            "SetColour" => {
                let c = [num(a, 0)?, num(a, 1)?, num(a, 2)?];
                Self::children(&mut self.lights, child)
                    .into_iter()
                    .for_each(|l| l.colour = Some(c));
                vec![]
            }
            "GetColour" => {
                let c = self
                    .lights
                    .get(child)
                    .and_then(|l| l.colour)
                    .unwrap_or([1.0; 3]);
                c.iter().map(|v| n(*v)).collect()
            }
            "SetRange" => {
                let v = num(a, 0)?;
                Self::children(&mut self.lights, child)
                    .into_iter()
                    .for_each(|l| l.range = Some(v));
                vec![]
            }
            "GetRange" => vec![n(self
                .lights
                .get(child)
                .and_then(|l| l.range)
                .unwrap_or(10.0))],
            "SetUmbraAngle" => {
                let v = num(a, 0)?;
                Self::children(&mut self.lights, child)
                    .into_iter()
                    .for_each(|l| l.umbra = Some(v));
                vec![]
            }
            "GetUmbraAngle" => vec![n(self
                .lights
                .get(child)
                .and_then(|l| l.umbra)
                .unwrap_or(0.0))],
            "SetPenumbraAngle" => {
                let v = num(a, 0)?;
                Self::children(&mut self.lights, child)
                    .into_iter()
                    .for_each(|l| l.penumbra = Some(v));
                vec![]
            }
            "GetPenumbraAngle" => vec![n(self
                .lights
                .get(child)
                .and_then(|l| l.penumbra)
                .unwrap_or(0.0))],
            "SetParameter" => {
                self.sound_parameters
                    .insert((child.to_string(), text(a, 0)?), num(a, 1)?);
                vec![]
            }
            _ => return None,
        })
    }
}

/// `OnControlValueChange` for a control.
fn changed(name: &str, value: f32) -> Callback {
    Callback::new("OnControlValueChange", vec![s(name), n(0.0), n(value)])
}

impl Object for VehicleObject {
    fn is_active(&self) -> bool {
        !self.inactive
    }

    fn call(&mut self, child: &str, func: &str, args: &[Value]) -> Option<LResult<Vec<Value>>> {
        if func == "ActivateEntity" {
            self.activate(child, num(args, 0) == Some(1.0));
            return Some(Ok(vec![]));
        }
        let r = if child.is_empty() {
            self.call_control(func, args)
                .or_else(|| self.call_vehicle(func, args))
                .or_else(|| self.call_model(child, func, args))
        } else {
            self.call_child(child, func, args)
                .or_else(|| {
                    if child == "*" {
                        self.call_control(func, args)
                            .or_else(|| self.call_vehicle(func, args))
                    } else {
                        None
                    }
                })
                .or_else(|| self.call_model(child, func, args))
        };
        r.map(Ok)
    }

    fn frame(&mut self, dt: f64) -> Vec<Callback> {
        self.controls
            .propose(dt)
            .into_iter()
            .map(|(name, value)| changed(&name, value))
            .collect()
    }

    fn restored(&self) -> Vec<(Callback, bool)> {
        let mut restored = Vec::new();
        for (name, value, told) in self.controls.restored() {
            restored.push((changed(&name, value), told));
            // A horn that was sounding is quiet again, without a word.
            if name == "Horn" {
                restored.push((changed(&name, 0.0), false));
            }
        }
        restored
    }

    fn unhandled(&mut self, cb: &Callback) {
        if cb.name == "OnControlValueChange"
            && let (Some(name), Some(v)) = (text(&cb.args, 0), num(&cb.args, 2))
        {
            self.controls.apply(&name, v);
        }
    }

    fn drain_events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }
}

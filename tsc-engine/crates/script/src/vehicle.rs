//! The stock rail vehicle: what `Call("Fn", ...)` reaches from an engine, coach or wagon script.
//!
//! Inputs from the simulation are plain fields ([`VehicleState`]); what scripts set (nodes,
//! emitters, lights, text, failures ...) is kept here for the renderer and physics to read.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use controls::ControlSet;
use lua::{LResult, Value};

use crate::args::{b, flag, int, n, num, s, text};
use crate::object::{Callback, Event, Object};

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
    pub curvature: f32,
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
    pub tender_water_capacity: f32,
    pub tender_water: f32,
    pub firebox_mass: f32,
    /// Result of `GetNextSpeedLimit` / `GetNextRestrictiveSignal`, from the track model:
    /// `(kind, value, distance)` and `(kind, state, distance, map state)`; `None` = nothing found.
    pub next_speed_limit: Option<(f32, f32, f32)>,
    pub next_signal: Option<(f32, f32, f32, f32)>,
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

#[derive(Clone, Debug)]
pub struct Light {
    pub active: bool,
    pub colour: [f32; 3],
    pub range: f32,
    pub umbra: f32,
    pub penumbra: f32,
}

impl Default for Light {
    fn default() -> Self {
        Light {
            active: false,
            colour: [1.0; 3],
            range: 10.0,
            umbra: 0.0,
            penumbra: 0.0,
        }
    }
}

pub struct VehicleObject {
    pub controls: ControlSet,
    pub state: VehicleState,
    /// Controls the player may not touch (`LockControl`); scripts still can.
    locked: HashSet<String>,
    all_locked: bool,
    /// Node visibility set by `ActivateNode` (absent = never set).
    pub nodes: HashMap<String, bool>,
    /// `SetText` per node.
    pub texts: HashMap<String, String>,
    /// The animations of the vehicle's model, which scripts move (`AddTime`, `SetTime`, `Reset`
    /// and, on scenario objects, `PlayAnim` and the rest).
    pub clips: animation::Clips,
    pub emitters: HashMap<String, Emitter>,
    pub lights: HashMap<String, Light>,
    pub wiper_pairs: i32,
    wipers: HashMap<(i32, i32), f32>,
    /// `SetFailureValue` / `SetBrakeFailureValue`.
    pub failures: HashMap<String, f32>,
    /// `SetPowerProportion(index, value)`.
    pub power_proportion: HashMap<i32, f32>,
    pub rv_number: String,
    pub position: [f32; 3],
    /// Whether there is a vehicle in front of and behind this one, as it faces (for
    /// `SendConsistMessage`'s result). Set by whoever holds the consist.
    pub neighbours: [bool; 2],
    /// Controls a script has given a value other than 0 (`SetControlValue` /
    /// `SetControlTargetValue`), so the host can tell which levers a script drives.
    pub driven_by_script: HashSet<String>,
    /// Parameters set on sound components (`SetParameter`), by child and name.
    pub sound_parameters: HashMap<(String, String), f32>,
    events: Vec<Event>,
}

impl VehicleObject {
    pub fn new(controls: ControlSet) -> VehicleObject {
        VehicleObject {
            controls,
            state: VehicleState::default(),
            locked: HashSet::new(),
            all_locked: false,
            nodes: HashMap::new(),
            texts: HashMap::new(),
            clips: animation::Clips::default(),
            emitters: HashMap::new(),
            lights: HashMap::new(),
            wiper_pairs: 0,
            wipers: HashMap::new(),
            failures: HashMap::new(),
            power_proportion: HashMap::new(),
            rv_number: String::new(),
            position: [0.0; 3],
            neighbours: [true; 2],
            driven_by_script: HashSet::new(),
            sound_parameters: HashMap::new(),
            events: Vec::new(),
        }
    }

    pub fn into_ref(self) -> Rc<RefCell<VehicleObject>> {
        Rc::new(RefCell::new(self))
    }

    /// Whether the player may move this control right now.
    pub fn player_may_use(&self, name: &str) -> bool {
        !self.all_locked && !self.locked.contains(name)
    }

    /// Lock or unlock the player's input on every control (`ScenarioManager:LockControls`).
    pub fn set_all_locked(&mut self, locked: bool) {
        self.all_locked = locked;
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
            "IsControlLocked" => vec![b(
                text(a, 0).is_some_and(|c| self.locked.contains(&c)) || self.all_locked
            )],
            "LockControls" => {
                self.all_locked = true;
                vec![]
            }
            "UnlockControls" => {
                self.all_locked = false;
                vec![]
            }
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
            "GetCurvature" => vec![n(st.curvature)],
            "GetCurvatureAhead" => vec![n(st.curvature)],
            "GetTotalMass" => vec![n(st.total_mass)],
            "GetConsistTotalMass" => vec![n(st.consist_mass)],
            "GetConsistLength" => vec![n(st.consist_length)],
            "GetConsistType" => vec![n(st.consist_type as f32)],
            "GetIsPlayer" => vec![b(st.is_player)],
            "GetIsDeadEngine" => vec![b(st.is_dead)],
            "GetIsEngineWithKey" => vec![b(st.has_key)],
            "GetIsInTunnel" => vec![b(st.in_tunnel)],
            "GetIsNearCamera" => vec![b(st.near_camera)],
            "GetFuelLevel" => vec![n(st.fuel_level)],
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
            // ASSUMPTION(Q18): the second result is the signal limit and only comes with component 1;
            // without a limit a very large number stands for "no limit".
            "GetCurrentSpeedLimit" => {
                let none = 1.0e6;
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
            "GetNextSpeedLimit" => match st.next_speed_limit {
                Some((k, v, d)) => vec![n(k), n(v), n(d)],
                None => vec![n(-1.0)],
            },
            "GetNextRestrictiveSignal" => match st.next_signal {
                Some((k, state, d, map)) => vec![n(k), n(state), n(d), n(map)],
                None => vec![n(-1.0)],
            },
            "SendConsistMessage" => {
                self.events.push(Event::ConsistMessage {
                    id: int(a, 0)?,
                    text: text(a, 1).unwrap_or_default(),
                    direction: int(a, 2).unwrap_or(0),
                });
                // 1 or 0, pushed as GetIsPlayer does (a capture shows the number 1): is there a vehicle on that side.
                let side = usize::from(int(a, 2).unwrap_or(0) != 0);
                vec![b(self.neighbours[side])]
            }
            "SetPowerProportion" => {
                self.power_proportion.insert(int(a, 0)?, num(a, 1)?);
                vec![]
            }
            "SetFailureValue" | "SetBrakeFailureValue" => {
                let key = text(a, 0)?;
                self.failures.insert(key, num(a, 1)?);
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
            _ => return None,
        })
    }

    fn call_model(&mut self, func: &str, a: &[Value]) -> Option<Vec<Value>> {
        Some(match func {
            "ActivateNode" => {
                self.nodes.insert(text(a, 0)?, flag(a, 1));
                vec![]
            }
            "SetText" => {
                // SetText(text, set): `set` is the node's index; one text per call, kept by index
                let t = text(a, 0)?;
                self.texts.insert(int(a, 1).unwrap_or(0).to_string(), t);
                vec![]
            }
            // The result is what did not fit: past the end positive, before the start negative.
            "AddTime" | "AddAnimTime" => {
                let left_over = self.clips.add_time(&text(a, 0)?, num(a, 1)?);
                vec![n(left_over.unwrap_or(0.0))]
            }
            "SetTime" => {
                let left_over = self.clips.set_time(&text(a, 0)?, num(a, 1)?);
                vec![n(left_over.unwrap_or(0.0))]
            }
            "SetAnimTime" => {
                // Held between 0 and the length, with nothing returned.
                let (name, time) = (text(a, 0)?, num(a, 1)?);
                self.clips.set_time(&name, time);
                vec![]
            }
            "Reset" | "ResetAnim" => {
                self.clips.reset(&text(a, 0)?);
                vec![]
            }
            "PlayAnim" => {
                self.clips
                    .play(&text(a, 0)?, flag(a, 1), num(a, 2).unwrap_or(1.0));
                vec![]
            }
            "StopAnim" => {
                self.clips.stop(&text(a, 0)?);
                vec![]
            }
            "GetAnimTime" => vec![n(self.clips.time(&text(a, 0)?).unwrap_or(0.0))],
            "GetAnimLength" => vec![n(self.clips.length(&text(a, 0)?).unwrap_or(0.0))],
            _ => return None,
        })
    }

    fn call_child(&mut self, child: &str, func: &str, a: &[Value]) -> Option<Vec<Value>> {
        Some(match func {
            // Some scripts query a named cab node for its position. Until model-node transforms
            // are wired into scripts, use the vehicle's current position; the 156 uses only the
            // height delta to determine the gradient direction (Q30).
            "getNearPosition" => self.position.iter().copied().map(n).collect(),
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
                    .for_each(|l| l.active = v);
                vec![]
            }
            "SetColour" => {
                let c = [num(a, 0)?, num(a, 1)?, num(a, 2)?];
                Self::children(&mut self.lights, child)
                    .into_iter()
                    .for_each(|l| l.colour = c);
                vec![]
            }
            "GetColour" => {
                let c = self.lights.get(child).map_or([1.0; 3], |l| l.colour);
                c.iter().map(|v| n(*v)).collect()
            }
            "SetRange" => {
                let v = num(a, 0)?;
                Self::children(&mut self.lights, child)
                    .into_iter()
                    .for_each(|l| l.range = v);
                vec![]
            }
            "GetRange" => vec![n(self.lights.get(child).map_or(0.0, |l| l.range))],
            "SetUmbraAngle" => {
                let v = num(a, 0)?;
                Self::children(&mut self.lights, child)
                    .into_iter()
                    .for_each(|l| l.umbra = v);
                vec![]
            }
            "GetUmbraAngle" => vec![n(self.lights.get(child).map_or(0.0, |l| l.umbra))],
            "SetPenumbraAngle" => {
                let v = num(a, 0)?;
                Self::children(&mut self.lights, child)
                    .into_iter()
                    .for_each(|l| l.penumbra = v);
                vec![]
            }
            "GetPenumbraAngle" => vec![n(self.lights.get(child).map_or(0.0, |l| l.penumbra))],
            "SetParameter" => {
                self.sound_parameters
                    .insert((child.to_string(), text(a, 0)?), num(a, 1)?);
                vec![]
            }
            _ => return None,
        })
    }
}

impl Object for VehicleObject {
    fn call(&mut self, child: &str, func: &str, args: &[Value]) -> Option<LResult<Vec<Value>>> {
        let r = if child.is_empty() {
            self.call_control(func, args)
                .or_else(|| self.call_vehicle(func, args))
                .or_else(|| self.call_model(func, args))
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
                .or_else(|| self.call_model(func, args))
        };
        r.map(Ok)
    }

    fn frame(&mut self, dt: f64) -> Vec<Callback> {
        self.controls
            .propose(dt)
            .into_iter()
            .map(|(name, v)| Callback::new("OnControlValueChange", vec![s(&name), n(0.0), n(v)]))
            .collect()
    }

    fn initial_callbacks(&mut self) -> Vec<Callback> {
        let names: Vec<String> = self.controls.names().map(str::to_string).collect();
        names
            .into_iter()
            .filter_map(|name| {
                let v = self.controls.value(&name)?;
                Some(Callback::new(
                    "OnControlValueChange",
                    vec![s(&name), n(0.0), n(v)],
                ))
            })
            .collect()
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

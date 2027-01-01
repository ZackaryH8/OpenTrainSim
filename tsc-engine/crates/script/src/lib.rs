//! Script host: loads the game's Lua scripts, runs their lifecycle and answers their API calls.
//!
//! Specs: `script-lifecycle.md`, `lua-runtime.md`, `controls.md` and `lua-api/*`.
//!
//! - [`ScriptHost`] owns the scripts (one Lua state each), the update list and the pause state.
//! - [`Object`] is what a script's `Call(...)` talks to; [`VehicleObject`] is the stock rail vehicle.
//! - [`Scenario`] answers `SysCall(...)` for the scenario and the global managers.

mod args;
mod host;
mod object;
mod scenario;
mod track;
mod train;
mod vehicle;

pub use host::{Handled, MAX_DT, ScriptHost, ScriptId, ScriptKind};
pub use object::{Callback, Event, Object, ObjectRef};
pub use scenario::{
    Message, MessageKind, Recorded, Request, Scenario, ScenarioRef, ScenarioState, Weather,
};
pub use track::{NextLimit, RestrictiveSignal, SignalsNear, SpeedSign, TrackProfile};
pub use vehicle::{
    Child, ChildKind, Emitter, Follower, Light, LightDefaults, ModelPart, VehicleObject,
    VehicleState, child_key,
};

pub use lua::{LResult, Throw, Value};

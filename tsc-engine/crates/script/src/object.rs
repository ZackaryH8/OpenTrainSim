use std::cell::RefCell;
use std::rc::Rc;

use lua::{LResult, Value};

pub type ObjectRef = Rc<RefCell<dyn Object>>;

/// A function the game calls in a script, with its arguments.
#[derive(Clone, Debug)]
pub struct Callback {
    pub name: String,
    pub args: Vec<Value>,
}

impl Callback {
    pub fn new(name: &str, args: Vec<Value>) -> Callback {
        Callback {
            name: name.to_string(),
            args,
        }
    }
}

/// Something a script did that the rest of the simulation has to act on.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// `SendConsistMessage(id, text, direction)`: deliver `OnConsistMessage` along the consist.
    ConsistMessage {
        id: i32,
        text: String,
        direction: i32,
    },
    /// `SendSignalMessage(message, parameter, direction, link, ...)`.
    SignalMessage {
        message: i32,
        parameter: String,
        direction: i32,
        link: i32,
    },
    /// `SetSignalState`, `SetCrossingState`, `Set2DMapSignalState`, ... : the new state.
    SignalState {
        state: i32,
    },
    CrossingState {
        state: i32,
    },
    /// A script asked for a camera, a sound, a message ... Hosts may ignore what they lack.
    Other {
        what: String,
        args: Vec<String>,
    },
}

/// What a script's `Call("Fn", ...)` reaches: a vehicle, a signal, a piece of scenery.
pub trait Object {
    /// Run `func` on `child` ("" for the object itself, "*" for any part, otherwise a part's
    /// name). `None` when nothing here implements it (the script then gets no result).
    fn call(&mut self, child: &str, func: &str, args: &[Value]) -> Option<LResult<Vec<Value>>>;

    /// Moves what moves by itself (levers) for one frame and says what the scripts should hear.
    fn frame(&mut self, _dt: f64) -> Vec<Callback> {
        Vec::new()
    }

    /// The first reports after the scripts are loaded (one per control, spec: lifecycle).
    fn initial_callbacks(&mut self) -> Vec<Callback> {
        Vec::new()
    }

    /// No script handled `cb`: do what the game does on its own (spec: controls, rule 7).
    fn unhandled(&mut self, _cb: &Callback) {}

    /// Events raised since the last call.
    fn drain_events(&mut self) -> Vec<Event> {
        Vec::new()
    }
}

//! What a script's calls reach: the object trait, and what a script did that the simulation must act on.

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
    /// A script asked for a camera, a sound, a message ... Hosts may ignore what they lack.
    Other { what: String, args: Vec<String> },
}

/// What a script's `Call("Fn", ...)` reaches: a vehicle, a piece of scenery. Signals have their
/// own crate.
pub trait Object {
    /// Run `func` on `child` ("" for the object itself, "*" for any part, otherwise a part's
    /// name). `None` when nothing here implements it (the script then gets no result).
    fn call(&mut self, child: &str, func: &str, args: &[Value]) -> Option<LResult<Vec<Value>>>;

    /// Whether `ActivateEntity` has left it on. Its scripts are not updated while it is off.
    fn is_active(&self) -> bool {
        true
    }

    /// Moves what moves by itself (levers) for one frame, one `part` at a time from 0, and says
    /// what the scripts should hear of that part. `None` past the last.
    fn frame(&mut self, _dt: f64, _part: usize) -> Option<Vec<Callback>> {
        None
    }

    /// What each control of a saved game is, in order, and whether the scripts hear of it
    /// (spec: `save-load.md`).
    fn restored(&self) -> Vec<(Callback, bool)> {
        Vec::new()
    }

    /// No script handled `cb`: do what the game does on its own (spec: controls, rule 7).
    fn unhandled(&mut self, _cb: &Callback) {}

    /// Events raised since the last call.
    fn drain_events(&mut self) -> Vec<Event> {
        Vec::new()
    }
}

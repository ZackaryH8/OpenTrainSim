//! Delivering messages to signal scripts.
//!
//! In the game a message is a plain nested call: the receiver runs before `SendSignalMessage`
//! returns, and may send on itself. A line of signals can pass one on over a hundred times. Here
//! each receiver runs in a coroutine, and a script that sends waits in its own while the receiver
//! runs. Scripts see the same order, and the native stack stays as it is however long the line.

use std::rc::Rc;

use lua::{CoStatus, Coroutine, LResult, Lua, Throw, Value, YIELD_ACROSS_C};

use crate::{LinkId, Shared, log_error};

/// How often one signal may be hearing messages at once: the game's limit on C calls in one Lua
/// state, of which every script has its own. It ends signals sending to each other without end.
const MOST_HEARING: usize = 200;

const FUNCTION: &str = "OnSignalMessage";

/// A message on its way to a signal.
pub(crate) struct Message {
    pub to: LinkId,
    pub message: i32,
    pub argument: String,
    pub direction: i32,
}

/// A script that has sent, and what its call returns once the message has been heard.
pub(crate) struct Sent {
    message: Message,
    returns: Vec<Value>,
}

/// A signal hearing a message.
struct Hearing {
    signal: usize,
    script: Rc<Coroutine>,
    /// What the script that sent it is waiting for.
    returns: Vec<Value>,
}

/// Has a script's call send `message` and then return `returns`.
pub(crate) fn send(
    lua: &mut Lua,
    shared: &Shared,
    message: Message,
    returns: Vec<Value>,
) -> LResult<Vec<Value>> {
    let waits = lua.can_yield()
        && match (&*shared.hearing.borrow(), lua.current_coroutine()) {
            (Some(hearing), Some(running)) => Rc::ptr_eq(hearing, &running),
            _ => false,
        };
    if waits {
        *shared.sent.borrow_mut() = Some(Sent { message, returns });
        return Err(Throw::Yield(Vec::new()));
    }
    // Sent from another function than `OnSignalMessage`, or from inside a `pcall` or a coroutine
    // of the script, which cannot be left waiting.
    deliver(lua, shared, message);
    Ok(returns)
}

/// Runs `OnSignalMessage` of the signal the message is for, and of all that it is passed on to,
/// before returning. Errors are logged, never raised.
pub(crate) fn deliver(lua: &mut Lua, shared: &Shared, message: Message) {
    let outer_globals = lua.globals.clone();
    let outer = shared.current.get();
    let outer_hearing = shared.hearing.take();

    // The scripts that have not finished, each waiting for the next; the last one runs.
    let mut line: Vec<Hearing> = Vec::new();
    let first = Sent {
        message,
        returns: Vec::new(),
    };
    let mut given = hear(lua, shared, &mut line, first);
    while let Some(last) = line.last() {
        let (signal, script) = (last.signal, last.script.clone());
        lua.globals = shared.data.borrow().signals[signal].globals.clone();
        shared.current.set(signal);
        *shared.hearing.borrow_mut() = Some(script.clone());
        let result = lua.resume(&script, given);
        if let Some(sent) = shared.sent.take() {
            given = hear(lua, shared, &mut line, sent);
            continue;
        }
        match result {
            Err(error) => log_error(shared, signal, FUNCTION, &Throw::Error(error)),
            // The script itself yielded, with nothing to take it up again.
            Ok(_) if script.st.borrow().status == CoStatus::Suspended => {
                log_error(shared, signal, FUNCTION, &Throw::msg(YIELD_ACROSS_C));
            }
            Ok(_) => {}
        }
        given = line.pop().map_or(Vec::new(), |done| done.returns);
        shared.data.borrow_mut().signals[signal].hearing -= 1;
    }

    lua.globals = outer_globals;
    shared.current.set(outer);
    *shared.hearing.borrow_mut() = outer_hearing;
}

/// Puts the receiver of a message at the end of the line, if its script hears messages. Returns
/// what the script then last in the line goes on with: the receiver's arguments, or what the
/// sender's call returns.
fn hear(lua: &mut Lua, shared: &Shared, line: &mut Vec<Hearing>, sent: Sent) -> Vec<Value> {
    let Sent { message, returns } = sent;
    let signal = message.to.signal;
    let found = {
        let data = shared.data.borrow();
        let receiver = data.signals.get(signal);
        receiver.map(|receiver| {
            (
                receiver.globals.borrow().get_str(FUNCTION),
                receiver.hearing,
            )
        })
    };
    let Some((function @ Value::Func(_), hearing)) = found else {
        return returns;
    };
    if hearing >= MOST_HEARING {
        log_error(shared, signal, FUNCTION, &Throw::msg("C stack overflow"));
        return returns;
    }
    let Value::Thread(script) = lua.new_coroutine(function) else {
        return returns;
    };
    shared.data.borrow_mut().signals[signal].hearing += 1;
    line.push(Hearing {
        signal,
        script,
        returns,
    });
    vec![
        Value::Num(message.message as f32),
        Value::str(&message.argument),
        Value::Num(message.direction as f32),
        Value::Num(message.to.link as f32),
    ]
}

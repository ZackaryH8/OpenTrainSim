//! A Lua 5.0.2 interpreter in safe Rust, matching the dialect the game's scripts run on:
//! single precision numbers, the 5.0 bytecode format (`.out`, `.luac`), the 5.0 standard library.
//!
//! Spec: `tsc-spec/specs/lua-runtime.md` and `formats/luac-out.md`. The embedding API is
//! [`Lua`] (load, call, register native functions) and [`Value`].

mod compiler;
mod fmt;
mod lexer;
pub mod opcode;
mod parser;
mod state;
mod stdlib;
mod table;
mod undump;
mod value;

pub use state::{Chunks, CoStatus, Coroutine, FileFinder, FileReader, Lua};
pub use stdlib::{arg_error, new_table};
pub use table::{InvalidKey, Table};
pub use value::{LResult, Native, NativeFn, Proto, Throw, Userdata, Value, YIELD_ACROSS_C};

pub use undump::undump;

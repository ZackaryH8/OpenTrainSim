//! Syntax tree → Lua 5.0 bytecode, using the same instruction idioms as `luac`.
//!
//! This file holds the compiler state and `compile`. The children: `scope` emits instructions and tracks
//! blocks and variables, `stmts` compiles functions and statements, and `exprs` compiles expressions.

use std::collections::HashMap;
use std::rc::Rc;

use crate::opcode::*;
use crate::parser::*;
use crate::value::{LocVar, Proto, Value};

mod exprs;
mod scope;
mod stmts;

type R<T> = Result<T, String>;

struct LocalVar {
    name: String,
    reg: usize,
    block: usize,
    /// Index of this local's entry in `Fs::locvars`.
    info: usize,
}

struct BlockInfo {
    is_loop: bool,
    has_upval: bool,
    breaks: Vec<usize>,
    start_free: usize,
    nvars: usize,
}

struct UpDesc {
    name: String,
    from_local: bool,
    idx: usize,
}

#[derive(Hash, PartialEq, Eq)]
enum KKey {
    Nil,
    Num(u32),
    Str(Vec<u8>),
}

struct Fs {
    code: Vec<u32>,
    lines: Vec<i32>,
    k: Vec<Value>,
    kmap: HashMap<KKey, usize>,
    protos: Vec<Rc<Proto>>,
    vars: Vec<LocalVar>,
    blocks: Vec<BlockInfo>,
    free: usize,
    max: usize,
    ups: Vec<UpDesc>,
    line: i32,
    locvars: Vec<LocVar>,
}

#[derive(Clone, Copy)]
enum VarRef {
    Local(usize),
    Up(usize),
    Global,
}

pub struct Compiler {
    fss: Vec<Fs>,
    chunk: String,
}

pub fn compile(src: &str, chunk: &str) -> R<Rc<Proto>> {
    let def = parse(src, chunk)?;
    let mut c = Compiler {
        fss: vec![],
        chunk: chunk.to_string(),
    };
    Ok(c.function(&def)?.0)
}

fn is_multi(e: &Expr) -> bool {
    matches!(e, Expr::Call { .. } | Expr::Method { .. })
}

fn collect_concat<'a>(e: &'a Expr, out: &mut Vec<&'a Expr>) {
    if let Expr::Bin(BinOp::Concat, l, r, _) = e {
        out.push(l);
        collect_concat(r, out);
    } else {
        out.push(e);
    }
}

impl Compiler {
    // ----- scopes ---------------------------------------------------------------------

    // ----- functions ------------------------------------------------------------------

    // ----- statements -----------------------------------------------------------------

    // ----- expressions ----------------------------------------------------------------
}

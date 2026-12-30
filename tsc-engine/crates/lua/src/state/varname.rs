//! Names for error messages: which local, global, field or method a bad value came from, as Lua 5.0's
//! `ldebug.c` finds them. A local is named from the local variable info when the chunk has it. Otherwise
//! the register is traced back to the instruction that last set it, and only a global, a field or a
//! method is reported.
//!
//! Only called when an error is already being raised, so the normal path never pays for it.

use super::*;

/// Whether instruction `i` may write register `reg`. Any write counts, including the conditional
/// one of `TEST`, so that a value is never traced past a write it doesn't come from.
fn may_write(i: u32, reg: usize) -> bool {
    let ra = a(i);
    match op(i) {
        LOADNIL => ra <= reg && reg <= b(i),
        SELF => reg == ra || reg == ra + 1,
        FORLOOP => reg >= ra && reg <= ra + 3,
        TFORPREP => reg == ra || reg == ra + 1,
        TFORLOOP => reg >= ra + 2,
        CALL | TAILCALL => reg >= ra,
        MOVE | LOADK | LOADBOOL | GETUPVAL | GETGLOBAL | GETTABLE | NEWTABLE | TEST | ADD | SUB
        | MUL | DIV | POW | UNM | NOT | CONCAT | CLOSURE => reg == ra,
        _ => false,
    }
}

/// The target of a jump-like instruction at `pc`: `JMP`, `FORLOOP`, `TFORPREP` and `TFORLOOP`'s
/// `JMP` all jump by `sBx` from the next instruction.
fn jump_dest(pc: usize, i: u32) -> Option<usize> {
    match op(i) {
        JMP | FORLOOP | TFORPREP => Some((pc as i64 + 1 + i64::from(sbx(i))) as usize),
        _ => None,
    }
}

/// The number of pseudo-instructions (one per upvalue) that follow the `CLOSURE` instruction.
fn upvalue_count(p: &Proto, closure: u32) -> usize {
    p.p.get(bx(closure)).map_or(0, |f| f.nups as usize)
}

/// Whether a closure in `p` captures register `reg`. Such a register is a local that a call can
/// change, so its value can't be traced.
fn captured(p: &Proto, reg: usize) -> bool {
    let mut pc = 0;
    while pc < p.code.len() {
        let i = p.code[pc];
        pc += 1;
        if op(i) == CLOSURE {
            let n = upvalue_count(p, i);
            let captures_reg = (pc..pc + n)
                .filter_map(|k| p.code.get(k))
                .any(|&u| op(u) == MOVE && b(u) == reg);
            if captures_reg {
                return true;
            }
            pc += n;
        }
    }
    false
}

/// The last instruction before `last` that certainly set `reg`, if one can be found. A write that
/// a forward jump may skip is not counted, and a backward jump from after `last` into the range
/// after the setter means a later write may reach `last`, so no setter is returned then.
fn find_setter(p: &Proto, last: usize, reg: usize) -> Option<usize> {
    let mut setter = None;
    let mut jump_target = 0;
    let mut pc = 0;
    while pc < last {
        let i = *p.code.get(pc)?;
        if let Some(dest) = jump_dest(pc, i).filter(|&d| pc < d && d <= last) {
            jump_target = jump_target.max(dest);
        }
        if may_write(i, reg) {
            setter = (pc >= jump_target).then_some(pc);
        }
        // the pseudo-instructions after a CLOSURE are not instructions of their own
        pc += 1 + if op(i) == CLOSURE {
            upvalue_count(p, i)
        } else {
            0
        };
    }
    let setter = setter?;
    // a backward jump from `last` on can carry a later write around to `last`
    let loops_back = (last..p.code.len())
        .any(|j| jump_dest(j, p.code[j]).is_some_and(|d| setter < d && d <= last));
    (!loops_back).then_some(setter)
}

/// The kind and name of the value in `reg` before instruction `pc`, e.g. `("global", "print")`.
pub(super) fn describe(p: &Proto, pc: usize, reg: usize) -> Option<(&'static str, String)> {
    // a named local is the variable itself, as in Lua 5.0, so it needs no tracing or capture check
    let local = p
        .locvars
        .iter()
        .rev()
        .find(|v| v.reg == reg && v.start <= pc && pc < v.end);
    if let Some(v) = local {
        return Some(("local", v.name.clone()));
    }
    if captured(p, reg) {
        return None;
    }
    let set = find_setter(p, pc, reg)?;
    let i = p.code[set];
    match op(i) {
        // a copy of a local (`a()` calls through a MOVE of `a`) is named as that local
        MOVE if b(i) < a(i) => describe(p, set, b(i)),
        GETGLOBAL => Some(("global", string_const(p, bx(i))?)),
        GETTABLE => Some(("field", key_name(p, c(i))?)),
        SELF => Some(("method", key_name(p, c(i))?)),
        _ => None,
    }
}

/// The operand in register `reg` before instruction `pc`, named as in `describe`, e.g. "global `x'".
/// A constant operand (`None`) has no name.
pub(super) fn operand(p: &Proto, pc: usize, reg: Option<usize>) -> Option<String> {
    let (kind, name) = describe(p, pc, reg?)?;
    Some(format!("{kind} `{name}'"))
}

/// The register of an RK operand, or `None` for a constant.
pub(super) fn register(rk: usize) -> Option<usize> {
    (rk < MAXSTACK as usize).then_some(rk)
}

fn string_const(p: &Proto, k: usize) -> Option<String> {
    match p.k.get(k)? {
        Value::Str(s) => Some(String::from_utf8_lossy(s).into_owned()),
        _ => None,
    }
}

/// A key operand: a constant string. A key in a register has no name.
fn key_name(p: &Proto, rk: usize) -> Option<String> {
    if rk >= MAXSTACK as usize {
        string_const(p, rk - MAXSTACK as usize)
    } else {
        None
    }
}

impl Lua {
    /// Turns the generic "attempt to index a nil value" or "attempt to call a nil value" into the
    /// named form, for the instruction at `pc` of `p` that failed on `v`. Only called on the error
    /// path, after the operation has failed.
    pub(super) fn name_failure(&self, e: Throw, p: &Proto, pc: usize, v: &Value) -> Throw {
        let i = p.code[pc];
        let (reg, what, mm) = match op(i) {
            GETTABLE | SELF => (b(i), "index", &self.names.index),
            SETTABLE => (a(i), "index", &self.names.newindex),
            CALL | TAILCALL => (a(i), "call", &self.names.call),
            _ => return e,
        };
        // a table fails on its key (`t[nil] = 1`), not on itself: only the value is named
        let table_key_error = what == "index" && matches!(v, Value::Table(_));
        if table_key_error || !self.metamethod(v, mm).is_nil() {
            return e;
        }
        match describe(p, pc, reg) {
            Some((kind, name)) => self.rt_error(format!(
                "attempt to {what} {kind} `{name}' (a {} value)",
                v.type_name()
            )),
            None => e,
        }
    }
}

//! The libraries of the game's Lua 5.0: base, string, math, table, coroutine, `io` and a small `os`.
//! Left out: `io.popen`, `os.execute`, `loadlib` and `debug`.

mod base;
mod co;
mod io;
mod lpattern;
mod math;
mod os;
mod string;
mod table;

use crate::state::Lua;
use crate::value::*;

pub fn open_all(l: &mut Lua) {
    base::open(l);
    string::open(l);
    math::open(l);
    table::open(l);
    co::open(l);
    os::open(l);
    io::open(l);
}

// ----- argument helpers -----------------------------------------------------------------

pub fn arg_error(l: &Lua, n: usize, fname: &str, msg: &str) -> Throw {
    l.rt_error(format!("bad argument #{n} to '{fname}' ({msg})"))
}

fn got(a: &[Value], i: usize) -> &'static str {
    a.get(i).map(|v| v.type_name()).unwrap_or("no value")
}

pub fn num(l: &Lua, a: &[Value], i: usize, f: &str) -> LResult<f32> {
    match a.get(i).and_then(|v| v.to_num()) {
        Some(n) => Ok(n),
        None => Err(arg_error(
            l,
            i + 1,
            f,
            &format!("number expected, got {}", got(a, i)),
        )),
    }
}

pub fn opt_num(l: &Lua, a: &[Value], i: usize, f: &str, d: f32) -> LResult<f32> {
    match a.get(i) {
        None | Some(Value::Nil) => Ok(d),
        _ => num(l, a, i, f),
    }
}

pub fn int(l: &Lua, a: &[Value], i: usize, f: &str) -> LResult<i64> {
    Ok(num(l, a, i, f)? as i64)
}

pub fn opt_int(l: &Lua, a: &[Value], i: usize, f: &str, d: i64) -> LResult<i64> {
    match a.get(i) {
        None | Some(Value::Nil) => Ok(d),
        _ => int(l, a, i, f),
    }
}

pub fn string(l: &Lua, a: &[Value], i: usize, f: &str) -> LResult<Str> {
    match a.get(i) {
        Some(Value::Str(s)) => Ok(s.clone()),
        Some(Value::Num(n)) => Ok(Value::Num(*n).to_display().as_bytes().into()),
        _ => Err(arg_error(
            l,
            i + 1,
            f,
            &format!("string expected, got {}", got(a, i)),
        )),
    }
}

pub fn table(l: &Lua, a: &[Value], i: usize, f: &str) -> LResult<TableRef> {
    match a.get(i) {
        Some(Value::Table(t)) => Ok(t.clone()),
        _ => Err(arg_error(
            l,
            i + 1,
            f,
            &format!("table expected, got {}", got(a, i)),
        )),
    }
}

pub fn any(l: &Lua, a: &[Value], i: usize, f: &str) -> LResult<Value> {
    match a.get(i) {
        Some(v) => Ok(v.clone()),
        None => Err(arg_error(l, i + 1, f, "value expected")),
    }
}

pub fn new_table() -> TableRef {
    std::rc::Rc::new(std::cell::RefCell::new(crate::table::Table::new()))
}

pub fn lib(l: &mut Lua, name: &str, funcs: Vec<(&'static str, Box<NativeFn>)>) -> TableRef {
    let t = new_table();
    for (n, f) in funcs {
        t.borrow_mut()
            .set_str(n, Value::Native(std::rc::Rc::new(Native { name: n, f })));
    }
    l.set_global(name, Value::Table(t.clone()));
    t
}

pub fn nf<F: Fn(&mut Lua, Vec<Value>) -> LResult<Vec<Value>> + 'static>(f: F) -> Box<NativeFn> {
    Box::new(f)
}

macro_rules! funcs {
    ($( $name:literal => $f:expr ),* $(,)?) => {
        vec![ $( ($name, crate::stdlib::nf($f)) ),* ]
    };
}
pub(crate) use funcs;

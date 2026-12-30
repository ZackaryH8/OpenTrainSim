//! Values, closures and prototypes.

use std::any::Any;
use std::cell::RefCell;
use std::rc::Rc;

use crate::state::Lua;
use crate::table::Table;

pub type Str = Rc<[u8]>;
pub type TableRef = Rc<RefCell<Table>>;
pub type UpRef = Rc<RefCell<Upval>>;
pub type LResult<T> = Result<T, Throw>;
pub type NativeFn = dyn Fn(&mut Lua, Vec<Value>) -> LResult<Vec<Value>>;

/// What unwinds the Rust stack: an error value, or a coroutine yield.
#[derive(Clone)]
pub enum Throw {
    Error(Value),
    Yield(Vec<Value>),
}

/// Lua 5.0's error for a yield inside a metamethod, `pcall` or other C call (ldo.c `lua_yield`).
pub const YIELD_ACROSS_C: &str = "attempt to yield across metamethod/C-call boundary";

impl Throw {
    pub fn msg(s: impl AsRef<str>) -> Throw {
        Throw::Error(Value::str(s.as_ref()))
    }

    /// The error rendered as text (non-string error values show their type).
    pub fn text(&self) -> String {
        match self {
            Throw::Error(v) => match v {
                Value::Str(s) => String::from_utf8_lossy(s).into_owned(),
                Value::Num(_) => v.to_display(),
                other => format!("({} error object)", other.type_name()),
            },
            Throw::Yield(_) => "attempt to yield outside a coroutine".into(),
        }
    }
}

impl std::fmt::Debug for Throw {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.text())
    }
}

pub struct Native {
    pub name: &'static str,
    pub f: Box<NativeFn>,
}

pub struct Userdata {
    pub data: RefCell<Box<dyn Any>>,
    pub meta: RefCell<Option<TableRef>>,
}

pub enum Upval {
    /// A local still on the stack of `owner` (None: the main thread), at slot `idx` of it.
    Open {
        owner: Option<Rc<crate::state::Coroutine>>,
        idx: usize,
    },
    Closed(Value),
}

pub struct Proto {
    pub source: String,
    pub line_defined: i32,
    pub nups: u8,
    pub num_params: u8,
    pub is_vararg: u8,
    pub max_stack: u8,
    pub code: Vec<u32>,
    pub k: Vec<Value>,
    pub p: Vec<Rc<Proto>>,
    pub lines: Vec<i32>,
    /// Local variable names (empty in stripped chunks), for error messages.
    pub locvars: Vec<LocVar>,
}

/// A named local: it lives in register `reg` for the instructions `start..end`.
pub struct LocVar {
    pub name: String,
    pub reg: usize,
    pub start: usize,
    pub end: usize,
}

pub struct Closure {
    pub proto: Rc<Proto>,
    pub upvals: Vec<UpRef>,
}

#[derive(Clone, Default)]
pub enum Value {
    #[default]
    Nil,
    Bool(bool),
    Num(f32),
    Str(Str),
    Table(TableRef),
    Func(Rc<Closure>),
    Native(Rc<Native>),
    Thread(Rc<crate::state::Coroutine>),
    Userdata(Rc<Userdata>),
}

impl Value {
    pub fn str(s: &str) -> Value {
        Value::Str(Rc::from(s.as_bytes()))
    }

    pub fn bytes(s: &[u8]) -> Value {
        Value::Str(Rc::from(s))
    }

    pub fn is_nil(&self) -> bool {
        matches!(self, Value::Nil)
    }

    pub fn truthy(&self) -> bool {
        !matches!(self, Value::Nil | Value::Bool(false))
    }

    pub fn type_name(&self) -> &'static str {
        match self {
            Value::Nil => "nil",
            Value::Bool(_) => "boolean",
            Value::Num(_) => "number",
            Value::Str(_) => "string",
            Value::Table(_) => "table",
            Value::Func(_) | Value::Native(_) => "function",
            Value::Thread(_) => "thread",
            Value::Userdata(_) => "userdata",
        }
    }

    pub fn raw_eq(&self, o: &Value) -> bool {
        match (self, o) {
            (Value::Nil, Value::Nil) => true,
            (Value::Bool(a), Value::Bool(b)) => a == b,
            (Value::Num(a), Value::Num(b)) => a == b,
            (Value::Str(a), Value::Str(b)) => Rc::ptr_eq(a, b) || a == b,
            (Value::Table(a), Value::Table(b)) => Rc::ptr_eq(a, b),
            (Value::Func(a), Value::Func(b)) => Rc::ptr_eq(a, b),
            (Value::Native(a), Value::Native(b)) => Rc::ptr_eq(a, b),
            (Value::Thread(a), Value::Thread(b)) => Rc::ptr_eq(a, b),
            (Value::Userdata(a), Value::Userdata(b)) => Rc::ptr_eq(a, b),
            _ => false,
        }
    }

    /// Number, or a string that reads as one (Lua's arithmetic coercion).
    pub fn to_num(&self) -> Option<f32> {
        match self {
            Value::Num(n) => Some(*n),
            Value::Str(s) => str_to_num(s),
            _ => None,
        }
    }

    /// String form used by `..`, `tostring` for numbers and strings.
    pub fn to_display(&self) -> String {
        match self {
            Value::Nil => "nil".into(),
            Value::Bool(b) => b.to_string(),
            Value::Num(n) => fmt_num(*n),
            Value::Str(s) => String::from_utf8_lossy(s).into_owned(),
            Value::Table(t) => format!("table: {:p}", Rc::as_ptr(t)),
            Value::Func(f) => format!("function: {:p}", Rc::as_ptr(f)),
            Value::Native(f) => format!("function: builtin: {:p}", Rc::as_ptr(f)),
            Value::Thread(t) => format!("thread: {:p}", Rc::as_ptr(t)),
            Value::Userdata(u) => format!("userdata: {:p}", Rc::as_ptr(u)),
        }
    }
}

/// A number printed as Lua's `%.14g` does, from the single precision value.
pub fn fmt_num(n: f32) -> String {
    if n.fract() == 0.0 && n.abs() < 1e14 {
        return format!("{}", n as i64);
    }
    crate::fmt::fmt_g(f64::from(n), 14, false)
}

/// Lua's string→number rule: decimal or `0x` hex, surrounding spaces allowed.
pub fn str_to_num(s: &[u8]) -> Option<f32> {
    let t = std::str::from_utf8(s)
        .ok()?
        .trim_matches(|c: char| c.is_ascii_whitespace());
    if t.is_empty() {
        return None;
    }
    let (neg, body) = match t.as_bytes()[0] {
        b'-' => (true, &t[1..]),
        b'+' => (false, &t[1..]),
        _ => (false, t),
    };
    let v = if let Some(h) = body.strip_prefix("0x").or_else(|| body.strip_prefix("0X")) {
        u64::from_str_radix(h, 16).ok()? as f64
    } else {
        if body.is_empty()
            || !body
                .bytes()
                .all(|c| c.is_ascii_digit() || matches!(c, b'.' | b'e' | b'E' | b'+' | b'-'))
        {
            return None;
        }
        body.parse::<f64>().ok()?
    };
    Some(if neg { -v } else { v } as f32)
}

impl std::fmt::Debug for Value {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Value::Str(s) => write!(f, "{:?}", String::from_utf8_lossy(s)),
            other => f.write_str(&other.to_display()),
        }
    }
}

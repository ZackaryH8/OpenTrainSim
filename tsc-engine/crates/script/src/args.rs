//! Reading script arguments the way the game does: leniently.

use lua::Value;

pub fn num(a: &[Value], i: usize) -> Option<f32> {
    a.get(i).and_then(Value::to_num)
}

pub fn int(a: &[Value], i: usize) -> Option<i32> {
    num(a, i).map(|n| n as i32)
}

pub fn text(a: &[Value], i: usize) -> Option<String> {
    match a.get(i)? {
        Value::Str(s) => Some(String::from_utf8_lossy(s).into_owned()),
        Value::Num(n) => Some(Value::Num(*n).to_display()),
        _ => None,
    }
}

/// Lua truth with the game's habit of writing flags as 0/1 numbers.
pub fn flag(a: &[Value], i: usize) -> bool {
    match a.get(i) {
        Some(Value::Num(n)) => *n != 0.0,
        Some(Value::Bool(b)) => *b,
        Some(Value::Nil) | None => false,
        Some(_) => true,
    }
}

pub fn n(v: f32) -> Value {
    Value::Num(v)
}

/// Functions documented as returning true/false return the numbers 1 and 0.
pub fn b(v: bool) -> Value {
    Value::Num(if v { 1.0 } else { 0.0 })
}

pub fn s(v: &str) -> Value {
    Value::str(v)
}

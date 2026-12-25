//! The `coroutine` library.

use super::*;

pub fn open(l: &mut Lua) {
    lib(
        l,
        "coroutine",
        funcs![
            "create" => |l, a| {
                let f = any(l, &a, 0, "create")?;
                if !matches!(f, Value::Func(_) | Value::Native(_)) {
                    return Err(arg_error(l, 1, "create", "Lua function expected"));
                }
                Ok(vec![l.new_coroutine(f)])
            },
            "resume" => |l, mut a| {
                let Some(Value::Thread(co)) = a.first().cloned() else {
                    return Err(arg_error(l, 1, "resume", "coroutine expected"));
                };
                a.remove(0);
                Ok(match l.resume(&co, a) {
                    Ok(mut r) => {
                        r.insert(0, Value::Bool(true));
                        r
                    }
                    Err(e) => vec![Value::Bool(false), e],
                })
            },
            "yield" => |_, a| Err(Throw::Yield(a)),
            "status" => |l, a| {
                let Some(Value::Thread(co)) = a.first() else {
                    return Err(arg_error(l, 1, "status", "coroutine expected"));
                };
                let s = match co.st.borrow().status {
                    crate::state::CoStatus::Suspended => "suspended",
                    crate::state::CoStatus::Running => "running",
                    crate::state::CoStatus::Normal => "normal",
                    crate::state::CoStatus::Dead => "dead",
                };
                Ok(vec![Value::str(s)])
            },
            "wrap" => |l, a| {
                let f = any(l, &a, 0, "wrap")?;
                let Value::Thread(co) = l.new_coroutine(f) else { unreachable!() };
                Ok(vec![l.native("wrap", move |l, a| match l.resume(&co, a) {
                    Ok(r) => Ok(r),
                    Err(e) => Err(Throw::Error(e)),
                })])
            },
        ],
    );
}

//! The `os` library: `time`, `clock` and `difftime`; `date` and `getenv` give nothing.

use super::*;

pub fn open(l: &mut Lua) {
    lib(
        l,
        "os",
        funcs![
            "time" => |_, _| Ok(vec![Value::Num(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as f32).unwrap_or(0.0))]),
            "clock" => |_, _| {
                thread_local!(static START: std::time::Instant = std::time::Instant::now());
                Ok(vec![Value::Num(START.with(|s| s.elapsed().as_secs_f32()))])
            },
            "difftime" => |l, a| Ok(vec![Value::Num(num(l, &a, 0, "difftime")? - opt_num(l, &a, 1, "difftime", 0.0)?)]),
            "date" => |_, _| Ok(vec![Value::str("")]),
            "getenv" => |_, _| Ok(vec![Value::Nil]),
        ],
    );
}

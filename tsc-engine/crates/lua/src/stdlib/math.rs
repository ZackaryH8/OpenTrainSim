//! The `math` library.

use super::*;

fn unary(l: &mut Lua, _t: &str, _n: &'static str) {
    let _ = l;
}

pub fn open(l: &mut Lua) {
    unary(l, "", "");
    macro_rules! f1 {
        ($name:literal, $e:expr) => {
            (
                $name,
                nf(|l: &mut Lua, a: Vec<Value>| {
                    let x = f64::from(num(l, &a, 0, $name)?);
                    let f: fn(f64) -> f64 = $e;
                    Ok(vec![Value::Num(f(x) as f32)])
                }),
            )
        };
    }
    let mut fs: Vec<(&'static str, Box<NativeFn>)> = vec![
        f1!("abs", f64::abs),
        f1!("ceil", f64::ceil),
        f1!("floor", f64::floor),
        f1!("sqrt", f64::sqrt),
        f1!("sin", |x| x.sin()),
        f1!("cos", |x| x.cos()),
        f1!("tan", |x| x.tan()),
        f1!("asin", |x| x.asin()),
        f1!("acos", |x| x.acos()),
        f1!("atan", |x| x.atan()),
        f1!("sinh", |x| x.sinh()),
        f1!("cosh", |x| x.cosh()),
        f1!("tanh", |x| x.tanh()),
        f1!("exp", |x| x.exp()),
        f1!("log", |x| x.ln()),
        f1!("log10", |x| x.log10()),
        f1!("deg", |x| x.to_degrees()),
        f1!("rad", |x| x.to_radians()),
    ];
    fs.extend(funcs![
        "atan2" => |l, a| Ok(vec![Value::Num(f64::from(num(l, &a, 0, "atan2")?).atan2(f64::from(num(l, &a, 1, "atan2")?)) as f32)]),
        "pow" => |l, a| Ok(vec![Value::Num(f64::from(num(l, &a, 0, "pow")?).powf(f64::from(num(l, &a, 1, "pow")?)) as f32)]),
        "fmod" => |l, a| Ok(vec![Value::Num(num(l, &a, 0, "fmod")? % num(l, &a, 1, "fmod")?)]),
        "mod" => |l, a| Ok(vec![Value::Num(num(l, &a, 0, "mod")? % num(l, &a, 1, "mod")?)]),
        "min" => |l, a| {
            let mut m = num(l, &a, 0, "min")?;
            for i in 1..a.len() {
                m = m.min(num(l, &a, i, "min")?);
            }
            Ok(vec![Value::Num(m)])
        },
        "max" => |l, a| {
            let mut m = num(l, &a, 0, "max")?;
            for i in 1..a.len() {
                m = m.max(num(l, &a, i, "max")?);
            }
            Ok(vec![Value::Num(m)])
        },
        "frexp" => |l, a| {
            let x = f64::from(num(l, &a, 0, "frexp")?);
            if x == 0.0 || !x.is_finite() {
                return Ok(vec![Value::Num(x as f32), Value::Num(0.0)]);
            }
            let e = x.abs().log2().floor() as i32 + 1;
            Ok(vec![Value::Num((x / 2f64.powi(e)) as f32), Value::Num(e as f32)])
        },
        "ldexp" => |l, a| Ok(vec![Value::Num((f64::from(num(l, &a, 0, "ldexp")?) * 2f64.powi(int(l, &a, 1, "ldexp")? as i32)) as f32)]),
        "random" => |l, a| {
            // xorshift64*; the sequence is ours, only the ranges follow the original
            let mut x = l.rng;
            x ^= x >> 12;
            x ^= x << 25;
            x ^= x >> 27;
            l.rng = x;
            let r = (x.wrapping_mul(0x2545F4914F6CDD1D) >> 40) as f64 / (1u64 << 24) as f64;
            Ok(vec![Value::Num(match a.len() {
                0 => r as f32,
                1 => {
                    let u = int(l, &a, 0, "random")?;
                    if u < 1 {
                        return Err(arg_error(l, 1, "random", "interval is empty"));
                    }
                    (r * u as f64).floor() as f32 + 1.0
                }
                _ => {
                    let (lo, hi) = (int(l, &a, 0, "random")?, int(l, &a, 1, "random")?);
                    if lo > hi {
                        return Err(arg_error(l, 2, "random", "interval is empty"));
                    }
                    (r * (hi - lo + 1) as f64).floor() as f32 + lo as f32
                }
            })])
        },
        "randomseed" => |l, a| {
            l.rng = (int(l, &a, 0, "randomseed")? as u64).wrapping_mul(0x9E3779B97F4A7C15) | 1;
            Ok(vec![])
        },
    ]);
    let t = lib(l, "math", fs);
    t.borrow_mut()
        .set_str("pi", Value::Num(std::f32::consts::PI));
}

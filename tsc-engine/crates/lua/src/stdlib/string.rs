//! The `string` library: `format`, `find`, `gsub` and the rest.

use std::cell::Cell;
use std::rc::Rc;

use super::lpattern::Matcher;
use super::*;
use crate::fmt::{fmt_e, fmt_g};

fn posrelat(pos: i64, len: usize) -> i64 {
    if pos >= 0 { pos } else { len as i64 + pos + 1 }
}

fn captures(l: &Lua, m: &Matcher, s: usize, e: usize, whole: bool) -> LResult<Vec<Value>> {
    let n = m.ncaptures(whole);
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        out.push(match m.capture_value(i, s, e).map_err(|x| l.rt_error(x))? {
            Ok(b) => Value::bytes(b),
            Err(pos) => Value::Num(pos as f32),
        });
    }
    Ok(out)
}

fn find_aux(l: &mut Lua, a: &[Value], find: bool) -> LResult<Vec<Value>> {
    let name = if find { "find" } else { "match" };
    let s = string(l, a, 0, name)?;
    let p = string(l, a, 1, name)?;
    let mut init = posrelat(opt_int(l, a, 2, name, 1)?, s.len()) - 1;
    init = init.clamp(0, s.len() as i64);
    let init = init as usize;
    let plain = a.get(3).is_some_and(Value::truthy);
    if find && (plain || !p.iter().any(|c| b"^$*+?.([%-".contains(c))) {
        if p.is_empty() {
            return Ok(vec![Value::Num((init + 1) as f32), Value::Num(init as f32)]);
        }
        if let Some(pos) = s[init..].windows(p.len()).position(|w| w == &*p) {
            let st = init + pos;
            return Ok(vec![
                Value::Num((st + 1) as f32),
                Value::Num((st + p.len()) as f32),
            ]);
        }
        return Ok(vec![Value::Nil]);
    }
    let anchor = p.first() == Some(&b'^');
    let pstart = usize::from(anchor);
    let mut m = Matcher::new(&s, &p);
    let mut s1 = init;
    loop {
        m.reset();
        if let Some(e) = m.do_match(s1, pstart).map_err(|x| l.rt_error(x))? {
            if find {
                let mut r = vec![Value::Num((s1 + 1) as f32), Value::Num(e as f32)];
                r.extend(captures(l, &m, s1, e, false)?);
                return Ok(r);
            }
            return captures(l, &m, s1, e, true);
        }
        s1 += 1;
        if s1 > s.len() || anchor {
            return Ok(vec![Value::Nil]);
        }
    }
}

fn gsub(l: &mut Lua, a: Vec<Value>) -> LResult<Vec<Value>> {
    let s = string(l, &a, 0, "gsub")?;
    let p = string(l, &a, 1, "gsub")?;
    let repl = a.get(2).cloned().unwrap_or(Value::Nil);
    if !matches!(
        repl,
        Value::Str(_) | Value::Num(_) | Value::Table(_) | Value::Func(_) | Value::Native(_)
    ) {
        return Err(arg_error(l, 3, "gsub", "string/function/table expected"));
    }
    let max_s = opt_int(l, &a, 3, "gsub", s.len() as i64 + 1)?;
    let anchor = p.first() == Some(&b'^');
    let pstart = usize::from(anchor);
    let mut m = Matcher::new(&s, &p);
    let mut out: Vec<u8> = Vec::new();
    let mut src = 0usize;
    let mut n = 0i64;
    while n < max_s {
        m.reset();
        let e = m.do_match(src, pstart).map_err(|x| l.rt_error(x))?;
        if let Some(e) = e {
            n += 1;
            let whole = &s[src..e];
            let rv = match &repl {
                Value::Str(_) | Value::Num(_) => {
                    let r = repl.to_display();
                    let rb = r.as_bytes();
                    let mut buf = Vec::new();
                    let mut i = 0;
                    while i < rb.len() {
                        if rb[i] != b'%' {
                            buf.push(rb[i]);
                        } else {
                            i += 1;
                            match rb.get(i) {
                                Some(d) if d.is_ascii_digit() => {
                                    if *d == b'0' {
                                        buf.extend_from_slice(whole);
                                    } else {
                                        match m
                                            .capture_value(usize::from(d - b'1'), src, e)
                                            .map_err(|x| l.rt_error(x))?
                                        {
                                            Ok(b) => buf.extend_from_slice(b),
                                            Err(pos) => {
                                                buf.extend_from_slice(pos.to_string().as_bytes())
                                            }
                                        }
                                    }
                                }
                                Some(c) => buf.push(*c),
                                None => {}
                            }
                        }
                        i += 1;
                    }
                    Value::bytes(&buf)
                }
                Value::Table(t) => {
                    let caps = captures(l, &m, src, e, true)?;

                    l.index(&Value::Table(t.clone()), &caps[0])?
                }
                f => {
                    let caps = captures(l, &m, src, e, true)?;
                    l.call1(f.clone(), caps)?
                }
            };
            match rv {
                Value::Nil | Value::Bool(false) => out.extend_from_slice(whole),
                Value::Str(b) => out.extend_from_slice(&b),
                Value::Num(x) => out.extend_from_slice(Value::Num(x).to_display().as_bytes()),
                other => {
                    return Err(l.rt_error(format!(
                        "invalid replacement value (a {})",
                        other.type_name()
                    )));
                }
            }
            if e > src {
                src = e;
            } else if src < s.len() {
                out.push(s[src]);
                src += 1;
            } else {
                break;
            }
        } else if src < s.len() {
            out.push(s[src]);
            src += 1;
        } else {
            break;
        }
        if anchor {
            break;
        }
    }
    out.extend_from_slice(&s[src.min(s.len())..]);
    Ok(vec![Value::bytes(&out), Value::Num(n as f32)])
}

struct Spec {
    left: bool,
    plus: bool,
    space: bool,
    alt: bool,
    zero: bool,
    width: usize,
    prec: Option<usize>,
}

fn pad(s: String, sp: &Spec, numeric: bool) -> String {
    if s.len() >= sp.width {
        return s;
    }
    let fill = sp.width - s.len();
    if sp.left {
        format!("{s}{}", " ".repeat(fill))
    } else if sp.zero && numeric {
        let (sign, rest) = match s.chars().next() {
            Some(c @ ('-' | '+' | ' ')) => (c.to_string(), s[1..].to_string()),
            _ => (String::new(), s),
        };
        format!("{sign}{}{rest}", "0".repeat(fill))
    } else {
        format!("{}{s}", " ".repeat(fill))
    }
}

fn sign(s: String, x: f64, sp: &Spec) -> String {
    if x >= 0.0 && !s.starts_with('-') {
        if sp.plus {
            return format!("+{s}");
        }
        if sp.space {
            return format!(" {s}");
        }
    }
    s
}

fn format(l: &mut Lua, a: Vec<Value>) -> LResult<Vec<Value>> {
    let f = string(l, &a, 0, "format")?;
    let mut out: Vec<u8> = Vec::new();
    let mut argi = 1;
    let mut i = 0;
    while i < f.len() {
        if f[i] != b'%' {
            out.push(f[i]);
            i += 1;
            continue;
        }
        i += 1;
        if f.get(i) == Some(&b'%') {
            out.push(b'%');
            i += 1;
            continue;
        }
        let mut sp = Spec {
            left: false,
            plus: false,
            space: false,
            alt: false,
            zero: false,
            width: 0,
            prec: None,
        };
        while let Some(c) = f.get(i) {
            match c {
                b'-' => sp.left = true,
                b'+' => sp.plus = true,
                b' ' => sp.space = true,
                b'#' => sp.alt = true,
                b'0' => sp.zero = true,
                _ => break,
            }
            i += 1;
        }
        while f.get(i).is_some_and(u8::is_ascii_digit) {
            sp.width = sp.width * 10 + usize::from(f[i] - b'0');
            i += 1;
        }
        if f.get(i) == Some(&b'.') {
            i += 1;
            let mut p = 0;
            while f.get(i).is_some_and(u8::is_ascii_digit) {
                p = p * 10 + usize::from(f[i] - b'0');
                i += 1;
            }
            sp.prec = Some(p);
        }
        let Some(&conv) = f.get(i) else {
            return Err(l.rt_error("invalid option in 'format'"));
        };
        i += 1;
        let argn = argi;
        argi += 1;
        let text: Vec<u8> = match conv {
            b'd' | b'i' => {
                let n = int(l, &a, argn, "format")?;
                let mut s = n.abs().to_string();
                if let Some(p) = sp.prec {
                    while s.len() < p {
                        s.insert(0, '0');
                    }
                }
                if n < 0 {
                    s.insert(0, '-');
                }
                pad(sign(s, n as f64, &sp), &sp, sp.prec.is_none()).into_bytes()
            }
            b'u' => pad((int(l, &a, argn, "format")? as u32).to_string(), &sp, true).into_bytes(),
            b'o' => pad(
                format!("{:o}", int(l, &a, argn, "format")? as u32),
                &sp,
                true,
            )
            .into_bytes(),
            b'x' => pad(
                format!(
                    "{}{:x}",
                    if sp.alt { "0x" } else { "" },
                    int(l, &a, argn, "format")? as u32
                ),
                &sp,
                true,
            )
            .into_bytes(),
            b'X' => pad(
                format!(
                    "{}{:X}",
                    if sp.alt { "0X" } else { "" },
                    int(l, &a, argn, "format")? as u32
                ),
                &sp,
                true,
            )
            .into_bytes(),
            b'c' => pad(
                (int(l, &a, argn, "format")? as u8 as char).to_string(),
                &sp,
                false,
            )
            .into_bytes(),
            b'e' | b'E' => {
                let x = f64::from(num(l, &a, argn, "format")?);
                pad(
                    sign(fmt_e(x, sp.prec.unwrap_or(6), conv == b'E'), x, &sp),
                    &sp,
                    x.is_finite(),
                )
                .into_bytes()
            }
            b'f' => {
                let x = f64::from(num(l, &a, argn, "format")?);
                let s = if x.is_finite() {
                    format!("{x:.*}", sp.prec.unwrap_or(6))
                } else {
                    fmt_g(x, 6, false)
                };
                pad(sign(s, x, &sp), &sp, x.is_finite()).into_bytes()
            }
            b'g' | b'G' => {
                let x = f64::from(num(l, &a, argn, "format")?);
                let s = fmt_g(x, sp.prec.unwrap_or(6), sp.alt);
                let s = if conv == b'G' { s.to_uppercase() } else { s };
                pad(sign(s, x, &sp), &sp, x.is_finite()).into_bytes()
            }
            b's' => {
                let v = any(l, &a, argn, "format")?;
                let sv = l.tostring(&v)?;
                let mut bytes: Vec<u8> = match &sv {
                    Value::Str(s) => s.to_vec(),
                    other => other.to_display().into_bytes(),
                };
                if let Some(p) = sp.prec {
                    bytes.truncate(p);
                }
                let s = String::from_utf8_lossy(&bytes).into_owned();
                if bytes.len() >= sp.width {
                    bytes
                } else {
                    pad(s, &sp, false).into_bytes()
                }
            }
            b'q' => {
                let s = string(l, &a, argn, "format")?;
                let mut q = vec![b'"'];
                for &c in s.iter() {
                    match c {
                        b'"' | b'\\' | b'\n' => {
                            q.push(b'\\');
                            q.push(c);
                        }
                        b'\r' => q.extend_from_slice(b"\\r"),
                        0 => q.extend_from_slice(b"\\000"),
                        c => q.push(c),
                    }
                }
                q.push(b'"');
                q
            }
            c => return Err(l.rt_error(format!("invalid option '%{}' to 'format'", c as char))),
        };
        out.extend_from_slice(&text);
    }
    Ok(vec![Value::bytes(&out)])
}

pub fn open(l: &mut Lua) {
    let t = lib(
        l,
        "string",
        funcs![
            "len" => |l, a| Ok(vec![Value::Num(string(l, &a, 0, "len")?.len() as f32)]),
            "sub" => |l, a| {
                let s = string(l, &a, 0, "sub")?;
                let n = s.len();
                let mut st = posrelat(int(l, &a, 1, "sub")?, n);
                let mut e = posrelat(opt_int(l, &a, 2, "sub", -1)?, n);
                if st < 1 {
                    st = 1;
                }
                if e > n as i64 {
                    e = n as i64;
                }
                Ok(vec![if st <= e { Value::bytes(&s[(st - 1) as usize..e as usize]) } else { Value::str("") }])
            },
            "upper" => |l, a| Ok(vec![Value::bytes(&string(l, &a, 0, "upper")?.to_ascii_uppercase())]),
            "lower" => |l, a| Ok(vec![Value::bytes(&string(l, &a, 0, "lower")?.to_ascii_lowercase())]),
            "reverse" => |l, a| {
                let mut v = string(l, &a, 0, "reverse")?.to_vec();
                v.reverse();
                Ok(vec![Value::bytes(&v)])
            },
            "rep" => |l, a| {
                let s = string(l, &a, 0, "rep")?;
                let n = int(l, &a, 1, "rep")?.max(0) as usize;
                if s.len().saturating_mul(n) > (1 << 28) {
                    return Err(l.rt_error("resulting string too large"));
                }
                Ok(vec![Value::bytes(&s.repeat(n))])
            },
            "byte" => |l, a| {
                let s = string(l, &a, 0, "byte")?;
                let st = posrelat(opt_int(l, &a, 1, "byte", 1)?, s.len()).max(1);
                let e = posrelat(opt_int(l, &a, 2, "byte", st)?, s.len()).min(s.len() as i64);
                Ok((st..=e).map(|i| Value::Num(f32::from(s[(i - 1) as usize]))).collect())
            },
            "char" => |l, a| {
                let mut v = Vec::new();
                for i in 0..a.len() {
                    let c = int(l, &a, i, "char")?;
                    if !(0..=255).contains(&c) {
                        return Err(arg_error(l, i + 1, "char", "invalid value"));
                    }
                    v.push(c as u8);
                }
                Ok(vec![Value::bytes(&v)])
            },
            "format" => format,
            "find" => |l, a| find_aux(l, &a, true),
            "match" => |l, a| find_aux(l, &a, false),
            "gsub" => gsub,
            "gfind" => |l, a| {
                let s = string(l, &a, 0, "gfind")?;
                let p = string(l, &a, 1, "gfind")?;
                let pos = Rc::new(Cell::new(0usize));
                Ok(vec![l.native("gfind_iter", move |l, _| {
                    let mut m = Matcher::new(&s, &p);
                    let mut src = pos.get();
                    while src <= s.len() {
                        m.reset();
                        if let Some(e) = m.do_match(src, 0).map_err(|x| l.rt_error(x))? {
                            pos.set(if e == src { e + 1 } else { e });
                            return captures(l, &m, src, e, true);
                        }
                        src += 1;
                    }
                    pos.set(s.len() + 1);
                    Ok(vec![Value::Nil])
                })])
            },
        ],
    );
    // strings index the string table: ("x"):upper()
    let meta = new_table();
    meta.borrow_mut().set_str("__index", Value::Table(t));
    l.string_meta = Some(meta);
}

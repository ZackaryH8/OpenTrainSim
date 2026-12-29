//! The `io` library: files and the standard streams, as in Lua 5.0 (no `popen`).

use std::cell::RefCell;
use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Seek, SeekFrom, Write};
use std::rc::Rc;

use super::*;

enum Kind {
    File(BufReader<File>),
    Stdin,
    Stdout,
    Stderr,
    Closed,
}

struct LFile(Kind);

fn new_file(kind: Kind, meta: &TableRef) -> Value {
    Value::Userdata(Rc::new(Userdata {
        data: RefCell::new(Box::new(LFile(kind))),
        meta: RefCell::new(Some(meta.clone())),
    }))
}

fn handle(l: &Lua, a: &[Value], i: usize, f: &str) -> LResult<Rc<Userdata>> {
    if let Some(Value::Userdata(u)) = a.get(i)
        && u.data.borrow().is::<LFile>()
    {
        return Ok(u.clone());
    }
    Err(arg_error(l, i + 1, f, "file expected"))
}

fn with<R>(l: &Lua, u: &Userdata, f: impl FnOnce(&mut LFile) -> R) -> LResult<R> {
    let mut d = u.data.borrow_mut();
    let file = d.downcast_mut::<LFile>().expect("checked by handle");
    if matches!(file.0, Kind::Closed) {
        return Err(l.rt_error("attempt to use a closed file"));
    }
    Ok(f(file))
}

fn read_one(r: &mut dyn BufRead, fmt: &Value) -> Option<Value> {
    if let Value::Num(n) = fmt {
        let want = *n as usize;
        let mut buf = vec![0u8; want];
        let mut got = 0;
        while got < want {
            match r.read(&mut buf[got..]) {
                Ok(0) | Err(_) => break,
                Ok(k) => got += k,
            }
        }
        if want > 0 && got == 0 {
            return None;
        }
        if want == 0 && r.fill_buf().map(|b| b.is_empty()).unwrap_or(true) {
            return None;
        }
        buf.truncate(got);
        return Some(Value::bytes(&buf));
    }
    let f = match fmt {
        Value::Str(s) => s.iter().copied().find(|c| *c != b'*').unwrap_or(b'l'),
        _ => b'l',
    };
    match f {
        b'a' => {
            let mut buf = Vec::new();
            let _ = r.read_to_end(&mut buf);
            Some(Value::bytes(&buf))
        }
        b'n' => {
            // skip white space, then take what can be part of a number
            loop {
                match r.fill_buf() {
                    Ok(b) if !b.is_empty() && b[0].is_ascii_whitespace() => r.consume(1),
                    _ => break,
                }
            }
            let mut tok = Vec::new();
            loop {
                match r.fill_buf() {
                    Ok(b)
                        if !b.is_empty()
                            && (b[0].is_ascii_alphanumeric()
                                || matches!(b[0], b'.' | b'+' | b'-')) =>
                    {
                        tok.push(b[0]);
                        r.consume(1);
                    }
                    _ => break,
                }
            }
            crate::value::str_to_num(&tok).map(Value::Num)
        }
        _ => {
            let mut buf = Vec::new();
            match r.read_until(b'\n', &mut buf) {
                Ok(0) | Err(_) => None,
                Ok(_) => {
                    if buf.last() == Some(&b'\n') {
                        buf.pop();
                    }
                    Some(Value::bytes(&buf))
                }
            }
        }
    }
}

fn read_formats(l: &Lua, file: &mut LFile, fmts: &[Value]) -> LResult<Vec<Value>> {
    let default = [Value::str("*l")];
    let fmts = if fmts.is_empty() { &default[..] } else { fmts };
    let mut out = Vec::new();
    for f in fmts {
        let v = match &mut file.0 {
            Kind::File(r) => read_one(r, f),
            Kind::Stdin => read_one(&mut std::io::stdin().lock(), f),
            _ => return Err(l.rt_error("file not opened for reading")),
        };
        match v {
            Some(v) => out.push(v),
            None => {
                out.push(Value::Nil);
                break;
            }
        }
    }
    Ok(out)
}

fn write_values(l: &Lua, file: &mut LFile, a: &[Value]) -> LResult<Vec<Value>> {
    for v in a {
        let bytes = match v {
            Value::Str(s) => s.to_vec(),
            Value::Num(n) => Value::Num(*n).to_display().into_bytes(),
            other => {
                return Err(l.rt_error(format!(
                    "bad argument to 'write' (string expected, got {})",
                    other.type_name()
                )));
            }
        };
        let r = match &mut file.0 {
            Kind::File(f) => f.get_mut().write_all(&bytes),
            Kind::Stdout => std::io::stdout().write_all(&bytes),
            Kind::Stderr => std::io::stderr().write_all(&bytes),
            _ => return Err(l.rt_error("file not opened for writing")),
        };
        if let Err(e) = r {
            return Ok(vec![Value::Nil, Value::str(&e.to_string())]);
        }
    }
    Ok(vec![Value::Bool(true)])
}

/// The message and `errno` a script sees when a file cannot be opened. Standard Lua takes both from
/// the C runtime, so they are the same on every system and in every language, unlike the operating
/// system's own text and codes.
fn c_error(e: &std::io::Error) -> (String, i32) {
    use std::io::ErrorKind;
    let (message, errno) = match e.kind() {
        ErrorKind::NotFound => ("No such file or directory", 2),
        ErrorKind::PermissionDenied => ("Permission denied", 13),
        _ => {
            let s = e.to_string();
            let s = s.split(" (os error").next().unwrap_or(&s).to_string();
            return (s, e.raw_os_error().unwrap_or(0));
        }
    };
    (message.to_string(), errno)
}

fn open_file(l: &Lua, name: &str, mode: &str) -> std::io::Result<File> {
    let found = (mode.starts_with('r') && !mode.contains('+'))
        .then(|| l.find_file.as_ref().and_then(|find| find(name)))
        .flatten();
    let plus = mode.contains('+');
    let mut o = OpenOptions::new();
    match mode.chars().next() {
        Some('r') => o.read(true).write(plus),
        Some('w') => o.write(true).create(true).truncate(true).read(plus),
        Some('a') => o.append(true).create(true).read(plus),
        _ => {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "invalid mode",
            ));
        }
    };
    match found {
        Some(path) => o.open(path),
        None => o.open(name),
    }
}

pub fn open(l: &mut Lua) {
    let meta = new_table();
    let methods = new_table();
    meta.borrow_mut()
        .set_str("__index", Value::Table(methods.clone()));
    let put = |name: &'static str, f: Box<NativeFn>| {
        methods
            .borrow_mut()
            .set_str(name, Value::Native(Rc::new(Native { name, f })));
    };
    put(
        "close",
        nf(|l, a| {
            let u = handle(l, &a, 0, "close")?;
            with(l, &u, |f| {
                if matches!(f.0, Kind::File(_)) {
                    f.0 = Kind::Closed;
                }
            })?;
            Ok(vec![Value::Bool(true)])
        }),
    );
    put(
        "read",
        nf(|l, a| {
            let u = handle(l, &a, 0, "read")?;
            with(l, &u, |f| read_formats(l, f, &a[1..]))?
        }),
    );
    put(
        "write",
        nf(|l, a| {
            let u = handle(l, &a, 0, "write")?;
            with(l, &u, |f| write_values(l, f, &a[1..]))?
        }),
    );
    put(
        "flush",
        nf(|l, a| {
            let u = handle(l, &a, 0, "flush")?;
            with(l, &u, |f| match &mut f.0 {
                Kind::File(r) => {
                    let _ = r.get_mut().flush();
                }
                Kind::Stdout => {
                    let _ = std::io::stdout().flush();
                }
                _ => {}
            })?;
            Ok(vec![])
        }),
    );
    put(
        "seek",
        nf(|l, a| {
            let u = handle(l, &a, 0, "seek")?;
            let whence = match a.get(1) {
                Some(Value::Str(s)) => String::from_utf8_lossy(s).into_owned(),
                _ => "cur".into(),
            };
            let off = opt_int(l, &a, 2, "seek", 0)?;
            with(l, &u, |f| match &mut f.0 {
                Kind::File(r) => {
                    let pos = match whence.as_str() {
                        "set" => SeekFrom::Start(off.max(0) as u64),
                        "end" => SeekFrom::End(off),
                        _ => SeekFrom::Current(off),
                    };
                    match r.seek(pos) {
                        Ok(p) => vec![Value::Num(p as f32)],
                        Err(e) => vec![Value::Nil, Value::str(&e.to_string())],
                    }
                }
                _ => vec![Value::Nil, Value::str("cannot seek")],
            })
        }),
    );
    put("setvbuf", nf(|_, _| Ok(vec![Value::Bool(true)])));
    let meta_lines = meta.clone();
    put(
        "lines",
        nf(move |l, a| {
            let u = handle(l, &a, 0, "lines")?;
            let _ = &meta_lines;
            Ok(vec![l.native("lines_iter", move |l, _| {
                let v = with(l, &u, |f| read_formats(l, f, &[]))??;
                Ok(vec![v.into_iter().next().unwrap_or(Value::Nil)])
            })])
        }),
    );

    let m = meta.clone();
    let open_fn = nf(move |l, a| {
        let name = string(l, &a, 0, "open")?;
        let name = String::from_utf8_lossy(&name).into_owned();
        let mode = match a.get(1) {
            Some(Value::Str(s)) => String::from_utf8_lossy(s).into_owned(),
            _ => "r".into(),
        };
        Ok(match open_file(l, &name, &mode) {
            Ok(f) => vec![new_file(Kind::File(BufReader::new(f)), &m)],
            Err(e) => {
                let (message, errno) = c_error(&e);
                vec![
                    Value::Nil,
                    Value::str(&format!("{name}: {message}")),
                    Value::Num(errno as f32),
                ]
            }
        })
    });
    let m = meta.clone();
    let lines_fn = nf(move |l, a| {
        let name = string(l, &a, 0, "lines")?;
        let name = String::from_utf8_lossy(&name).into_owned();
        let f = open_file(l, &name, "r")
            .map_err(|e| l.rt_error(format!("{name}: {}", c_error(&e).0)))?;
        let u = match new_file(Kind::File(BufReader::new(f)), &m) {
            Value::Userdata(u) => u,
            _ => unreachable!(),
        };
        Ok(vec![l.native("lines_iter", move |l, _| {
            let v = with(l, &u, |f| read_formats(l, f, &[]))??;
            Ok(vec![v.into_iter().next().unwrap_or(Value::Nil)])
        })])
    });
    let stdin = new_file(Kind::Stdin, &meta);
    let stdout = new_file(Kind::Stdout, &meta);
    let stderr = new_file(Kind::Stderr, &meta);
    let so = stdout.clone();
    let mut funcs: Vec<(&'static str, Box<NativeFn>)> =
        vec![("open", open_fn), ("lines", lines_fn)];
    funcs.extend(funcs![
        "close" => |l, a| {
            let u = handle(l, &a, 0, "close")?;
            with(l, &u, |f| {
                if matches!(f.0, Kind::File(_)) {
                    f.0 = Kind::Closed;
                }
            })?;
            Ok(vec![Value::Bool(true)])
        },
        "type" => |_, a| Ok(vec![match a.first() {
            Some(Value::Userdata(u)) if u.data.borrow().is::<LFile>() => {
                let closed = matches!(u.data.borrow().downcast_ref::<LFile>().map(|f| &f.0), Some(Kind::Closed));
                Value::str(if closed { "closed file" } else { "file" })
            }
            _ => Value::Nil,
        }]),
        "read" => |l, a| {
            let mut f = LFile(Kind::Stdin);
            read_formats(l, &mut f, &a)
        },
    ]);
    funcs.push((
        "write",
        nf(move |l, a| {
            let Value::Userdata(u) = &so else {
                unreachable!()
            };
            with(l, u, |f| write_values(l, f, &a))?
        }),
    ));
    let t = lib(l, "io", funcs);
    let mut t = t.borrow_mut();
    t.set_str("stdin", stdin);
    t.set_str("stdout", stdout);
    t.set_str("stderr", stderr);
}

//! The base library: `print`, `pairs`, `pcall`, `setmetatable` and the other global functions.

use std::rc::Rc;

use super::*;

pub fn open(l: &mut Lua) {
    l.set_global("_VERSION", Value::str("Lua 5.0.2"));
    let g = Value::Table(l.globals.clone());
    l.set_global("_G", g);

    l.register("print", |l, a| {
        let mut parts = Vec::with_capacity(a.len());
        for v in &a {
            let s = l.tostring(v)?;
            parts.push(s.to_display());
        }
        let line = parts.join("\t");
        (l.out)(&line);
        Ok(vec![])
    });
    l.register("type", |l, a| {
        let v = any(l, &a, 0, "type")?;
        Ok(vec![Value::str(v.type_name())])
    });
    l.register("tostring", |l, a| {
        let v = any(l, &a, 0, "tostring")?;
        Ok(vec![l.tostring(&v)?])
    });
    l.register("tonumber", |l, a| {
        let v = any(l, &a, 0, "tonumber")?;
        let base = opt_int(l, &a, 1, "tonumber", 10)?;
        if base == 10 {
            return Ok(vec![v.to_num().map(Value::Num).unwrap_or(Value::Nil)]);
        }
        let s = string(l, &a, 0, "tonumber")?;
        let t = String::from_utf8_lossy(&s).trim().to_lowercase();
        Ok(vec![
            i64::from_str_radix(&t, base as u32)
                .map(|n| Value::Num(n as f32))
                .unwrap_or(Value::Nil),
        ])
    });
    let next = l.native("next", |l, a| {
        let t = table(l, &a, 0, "next")?;
        let k = a.get(1).cloned().unwrap_or(Value::Nil);
        let r = t.borrow().next(&k);
        match r {
            Ok(Some((k, v))) => Ok(vec![k, v]),
            Ok(None) => Ok(vec![Value::Nil]),
            Err(_) => Err(l.rt_error("invalid key to `next'")),
        }
    });
    l.set_next(next.clone());
    l.set_global("next", next.clone());
    {
        let next = next.clone();
        l.register("pairs", move |l, a| {
            let t = table(l, &a, 0, "pairs")?;
            Ok(vec![next.clone(), Value::Table(t), Value::Nil])
        });
    }
    let iter = l.native("ipairs_iter", |l, a| {
        let t = table(l, &a, 0, "ipairs")?;
        let i = num(l, &a, 1, "ipairs")? as usize + 1;
        let v = t.borrow().get_int(i);
        Ok(if v.is_nil() {
            vec![Value::Nil]
        } else {
            vec![Value::Num(i as f32), v]
        })
    });
    l.register("ipairs", move |l, a| {
        let t = table(l, &a, 0, "ipairs")?;
        Ok(vec![iter.clone(), Value::Table(t), Value::Num(0.0)])
    });
    l.register("rawget", |l, a| {
        let t = table(l, &a, 0, "rawget")?;
        let k = any(l, &a, 1, "rawget")?;
        let v = t.borrow().get(&k);
        Ok(vec![v])
    });
    l.register("rawset", |l, a| {
        let t = table(l, &a, 0, "rawset")?;
        let k = any(l, &a, 1, "rawset")?;
        let v = any(l, &a, 2, "rawset")?;
        t.borrow_mut().set(k, v).map_err(|e| l.rt_error(e))?;
        Ok(vec![Value::Table(t)])
    });
    l.register("rawequal", |l, a| {
        let (x, y) = (any(l, &a, 0, "rawequal")?, any(l, &a, 1, "rawequal")?);
        Ok(vec![Value::Bool(x.raw_eq(&y))])
    });
    l.register("getmetatable", |l, a| {
        let v = any(l, &a, 0, "getmetatable")?;
        Ok(vec![match l.metatable(&v) {
            None => Value::Nil,
            Some(m) => {
                let p = m.borrow().get_str("__metatable");
                if p.is_nil() { Value::Table(m) } else { p }
            }
        }])
    });
    l.register("setmetatable", |l, a| {
        let t = table(l, &a, 0, "setmetatable")?;
        let m = match a.get(1) {
            Some(Value::Nil) => None,
            Some(Value::Table(m)) => Some(m.clone()),
            _ => return Err(arg_error(l, 2, "setmetatable", "nil or table expected")),
        };
        if let Some(old) = &t.borrow().meta
            && !old.borrow().get_str("__metatable").is_nil()
        {
            return Err(l.rt_error("cannot change a protected metatable"));
        }
        t.borrow_mut().meta = m;
        Ok(vec![Value::Table(t)])
    });
    l.register("assert", |l, a| {
        let v = any(l, &a, 0, "assert")?;
        if v.truthy() {
            return Ok(a);
        }
        let msg = match a.get(1) {
            Some(Value::Str(s)) => String::from_utf8_lossy(s).into_owned(),
            _ => "assertion failed!".into(),
        };
        Err(l.rt_error(msg))
    });
    l.register("error", |l, a| {
        let level = opt_int(l, &a, 1, "error", 1)?;
        match a.first() {
            Some(Value::Str(s)) if level > 0 => {
                Err(l.error_at(level as usize, &String::from_utf8_lossy(s)))
            }
            Some(v) => Err(Throw::Error(v.clone())),
            None => Err(Throw::Error(Value::Nil)),
        }
    });
    l.register("pcall", |l, mut a| {
        if a.is_empty() {
            return Err(arg_error(l, 1, "pcall", "value expected"));
        }
        let f = a.remove(0);
        Ok(match l.call(f, a) {
            Ok(mut r) => {
                r.insert(0, Value::Bool(true));
                r
            }
            Err(Throw::Error(e)) => {
                l.clear_traceback();
                vec![Value::Bool(false), e]
            }
            Err(y) => return Err(y),
        })
    });
    l.register("xpcall", |l, a| {
        let f = any(l, &a, 0, "xpcall")?;
        let h = any(l, &a, 1, "xpcall")?;
        Ok(match l.call(f, vec![]) {
            Ok(mut r) => {
                r.insert(0, Value::Bool(true));
                r
            }
            Err(Throw::Error(e)) => {
                l.clear_traceback();
                let mut r = l.call(h, vec![e])?;
                r.insert(0, Value::Bool(false));
                r
            }
            Err(y) => return Err(y),
        })
    });
    l.register("unpack", |l, a| {
        let t = table(l, &a, 0, "unpack")?;
        let i = opt_int(l, &a, 1, "unpack", 1)?;
        let n = t.borrow().len() as i64;
        let j = opt_int(l, &a, 2, "unpack", n)?;
        if j - i >= 8000 {
            return Err(l.rt_error("too many results to unpack"));
        }
        let b = t.borrow();
        Ok((i..=j).map(|k| b.get_int(k as usize)).collect())
    });
    l.register("collectgarbage", |_, _| Ok(vec![Value::Num(0.0)]));
    l.register("gcinfo", |_, _| Ok(vec![Value::Num(0.0)]));
    l.register("loadstring", |l, a| {
        let s = string(l, &a, 0, "loadstring")?;
        let name = match a.get(1) {
            Some(Value::Str(n)) => String::from_utf8_lossy(n).into_owned(),
            _ => String::from_utf8_lossy(&s).into_owned(),
        };
        Ok(match l.load(&s, &name) {
            Ok(f) => vec![f],
            Err(e) => vec![Value::Nil, Value::str(&e)],
        })
    });
    l.register("loadfile", |l, a| {
        let name = string(l, &a, 0, "loadfile")?;
        let name = String::from_utf8_lossy(&name).into_owned();
        Ok(match load_file(l, &name) {
            Ok(f) => vec![f],
            Err(e) => vec![Value::Nil, Value::str(&e)],
        })
    });
    l.register("dofile", |l, a| {
        let name = string(l, &a, 0, "dofile")?;
        let name = String::from_utf8_lossy(&name).into_owned();
        let f = load_file(l, &name).map_err(|e| l.rt_error(e))?;
        l.call(f, vec![])
    });
    // What `require` has run is kept in the global `_LOADED`, found through the caller's globals:
    // scripts that share this state but have their own globals each need their own.
    l.set_global("_LOADED", Value::Table(new_table()));
    l.register("require", |l, a| {
        let name = string(l, &a, 0, "require")?;
        let key = Value::Str(name.clone());
        let globals = Value::Table(l.globals.clone());
        let Value::Table(loaded) = l.index(&globals, &Value::str("_LOADED"))? else {
            return Err(l.rt_error("`_LOADED' is not a table"));
        };
        let have = loaded.borrow().get(&key);
        if have.truthy() {
            return Ok(vec![have]);
        }
        let n = String::from_utf8_lossy(&name).into_owned();
        // the game searches `?;?.lua` only
        let found = [n.clone(), format!("{n}.lua")]
            .into_iter()
            .find_map(|path| Some((l.read_file.as_ref()?(&path)?, path)));
        let Some((bytes, path)) = found else {
            return Err(l.rt_error(format!("could not load package `{n}' from path `?;?.lua'")));
        };
        let f = l
            .load(&bytes, &format!("@{path}"))
            .map_err(|e| l.rt_error(e))?;
        // The file can read its own name while it runs.
        let outer = l.get_global("_REQUIREDNAME");
        l.set_global("_REQUIREDNAME", key.clone());
        let result = l.call1(f, vec![]);
        l.set_global("_REQUIREDNAME", outer);
        let mut value = result?;
        if value.is_nil() {
            value = Value::Bool(true);
        }
        let _ = loaded.borrow_mut().set(key, value.clone());
        Ok(vec![value])
    });
    let _ = Rc::new(());
}

fn load_file(l: &mut Lua, name: &str) -> Result<Value, String> {
    let bytes = l
        .read_file
        .as_ref()
        .and_then(|r| r(name))
        .ok_or_else(|| format!("cannot open {name}"))?;
    l.load(&bytes, &format!("@{name}"))
}

//! The `table` library.

use super::*;

fn merge_sort(l: &mut Lua, v: Vec<Value>, cmp: &Option<Value>) -> LResult<Vec<Value>> {
    if v.len() <= 1 {
        return Ok(v);
    }
    let mid = v.len() / 2;
    let right = v[mid..].to_vec();
    let mut left = v;
    left.truncate(mid);
    let left = merge_sort(l, left, cmp)?;
    let right = merge_sort(l, right, cmp)?;
    let mut out = Vec::with_capacity(left.len() + right.len());
    let (mut i, mut j) = (0, 0);
    while i < left.len() && j < right.len() {
        let less = match cmp {
            Some(f) => l
                .call1(f.clone(), vec![right[j].clone(), left[i].clone()])?
                .truthy(),
            None => l.less_than(&right[j], &left[i])?,
        };
        if less {
            out.push(right[j].clone());
            j += 1;
        } else {
            out.push(left[i].clone());
            i += 1;
        }
    }
    out.extend_from_slice(&left[i..]);
    out.extend_from_slice(&right[j..]);
    Ok(out)
}

pub fn open(l: &mut Lua) {
    lib(
        l,
        "table",
        funcs![
            "getn" => |l, a| {
                let t = table(l, &a, 0, "getn")?;
                let n = t.borrow().get_str("n");
                Ok(vec![match n {
                    Value::Num(n) => Value::Num(n),
                    _ => Value::Num(t.borrow().len() as f32),
                }])
            },
            "setn" => |l, a| {
                let t = table(l, &a, 0, "setn")?;
                let n = num(l, &a, 1, "setn")?;
                t.borrow_mut().set_str("n", Value::Num(n));
                Ok(vec![])
            },
            "insert" => |l, a| {
                let t = table(l, &a, 0, "insert")?;
                let n = t.borrow().len();
                match a.len() {
                    2 => t.borrow_mut().set_int(n + 1, a[1].clone()),
                    3 => {
                        let pos = int(l, &a, 1, "insert")?.max(1) as usize;
                        t.borrow_mut().insert_at(pos, a[2].clone());
                    }
                    _ => return Err(l.rt_error("wrong number of arguments to 'insert'")),
                }
                Ok(vec![])
            },
            "remove" => |l, a| {
                let t = table(l, &a, 0, "remove")?;
                let n = t.borrow().len();
                if n == 0 {
                    return Ok(vec![Value::Nil]);
                }
                let pos = opt_int(l, &a, 1, "remove", n as i64)?.clamp(1, n as i64) as usize;
                let mut b = t.borrow_mut();
                let v = b.get_int(pos);
                for i in pos..n {
                    let x = b.get_int(i + 1);
                    b.set_int(i, x);
                }
                b.set_int(n, Value::Nil);
                Ok(vec![v])
            },
            "concat" => |l, a| {
                let t = table(l, &a, 0, "concat")?;
                let sep = match a.get(1) {
                    Some(Value::Nil) | None => Str::from(&b""[..]),
                    _ => string(l, &a, 1, "concat")?,
                };
                let i = opt_int(l, &a, 2, "concat", 1)?;
                let n = t.borrow().len() as i64;
                let j = opt_int(l, &a, 3, "concat", n)?;
                let mut out = Vec::new();
                for k in i..=j {
                    match t.borrow().get_int(k as usize) {
                        Value::Str(s) => out.extend_from_slice(&s),
                        Value::Num(x) => out.extend_from_slice(Value::Num(x).to_display().as_bytes()),
                        _ => return Err(l.rt_error("table contains non-strings")),
                    }
                    if k < j {
                        out.extend_from_slice(&sep);
                    }
                }
                Ok(vec![Value::bytes(&out)])
            },
            "sort" => |l, a| {
                let t = table(l, &a, 0, "sort")?;
                let cmp = match a.get(1) {
                    Some(Value::Nil) | None => None,
                    Some(f) => Some(f.clone()),
                };
                let n = t.borrow().len();
                let items: Vec<Value> = (1..=n).map(|i| t.borrow().get_int(i)).collect();
                let sorted = merge_sort(l, items, &cmp)?;
                let mut b = t.borrow_mut();
                for (i, v) in sorted.into_iter().enumerate() {
                    b.set_int(i + 1, v);
                }
                Ok(vec![])
            },
            "foreach" => |l, a| {
                let t = table(l, &a, 0, "foreach")?;
                let f = any(l, &a, 1, "foreach")?;
                let mut k = Value::Nil;
                loop {
                    let nx = t.borrow().next(&k);
                    match nx {
                        Ok(Some((nk, v))) => {
                            let r = l.call1(f.clone(), vec![nk.clone(), v])?;
                            if !r.is_nil() {
                                return Ok(vec![r]);
                            }
                            k = nk;
                        }
                        _ => return Ok(vec![]),
                    }
                }
            },
            "foreachi" => |l, a| {
                let t = table(l, &a, 0, "foreachi")?;
                let f = any(l, &a, 1, "foreachi")?;
                let n = t.borrow().len();
                for i in 1..=n {
                    let v = t.borrow().get_int(i);
                    let r = l.call1(f.clone(), vec![Value::Num(i as f32), v])?;
                    if !r.is_nil() {
                        return Ok(vec![r]);
                    }
                }
                Ok(vec![])
            },
        ],
    );
}

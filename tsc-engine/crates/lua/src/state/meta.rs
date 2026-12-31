//! Metatables and the operators that use them: indexing, arithmetic, comparison, concatenation and tostring.

use super::*;

impl Lua {
    pub fn metatable(&self, v: &Value) -> Option<TableRef> {
        match v {
            Value::Table(t) => t.borrow().meta.clone(),
            Value::Userdata(u) => u.meta.borrow().clone(),
            Value::Str(_) => self.string_meta.clone(),
            _ => None,
        }
    }

    pub(super) fn metamethod(&self, v: &Value, name: &Value) -> Value {
        match self.metatable(v) {
            Some(m) => m.borrow().get(name),
            None => Value::Nil,
        }
    }

    pub fn index(&mut self, t: &Value, k: &Value) -> LResult<Value> {
        let mut cur = t.clone();
        for _ in 0..100 {
            let h = match &cur {
                Value::Table(tb) => {
                    let b = tb.borrow();
                    let v = b.get(k);
                    if !v.is_nil() {
                        return Ok(v);
                    }
                    match &b.meta {
                        None => return Ok(Value::Nil),
                        Some(m) => {
                            let h = m.borrow().get(&self.names.index);
                            if h.is_nil() {
                                return Ok(Value::Nil);
                            }
                            h
                        }
                    }
                }
                other => {
                    let h = self.metamethod(other, &self.names.index);
                    if h.is_nil() {
                        return Err(self
                            .rt_error(format!("attempt to index a {} value", other.type_name())));
                    }
                    h
                }
            };
            if matches!(h, Value::Func(_) | Value::Native(_)) {
                let r = self.call_for_script(h, vec![cur, k.clone()])?;
                return Ok(r.into_iter().next().unwrap_or(Value::Nil));
            }
            cur = h;
        }
        Err(self.rt_error("loop in gettable"))
    }

    pub fn set_index(&mut self, t: &Value, k: Value, v: Value) -> LResult<()> {
        let mut cur = t.clone();
        for _ in 0..100 {
            let h = match &cur {
                Value::Table(tb) => {
                    let mut b = tb.borrow_mut();
                    let h = match &b.meta {
                        None => Value::Nil,
                        Some(m) => {
                            if b.get(&k).is_nil() {
                                m.borrow().get(&self.names.newindex)
                            } else {
                                Value::Nil
                            }
                        }
                    };
                    if h.is_nil() {
                        return b.set(k, v).map_err(|e| self.rt_error(e));
                    }
                    h
                }
                other => {
                    let h = self.metamethod(other, &self.names.newindex);
                    if h.is_nil() {
                        return Err(self
                            .rt_error(format!("attempt to index a {} value", other.type_name())));
                    }
                    h
                }
            };
            if matches!(h, Value::Func(_) | Value::Native(_)) {
                self.call_for_script(h, vec![cur, k, v])?;
                return Ok(());
            }
            cur = h;
        }
        Err(self.rt_error("loop in settable"))
    }

    pub fn tostring(&mut self, v: &Value) -> LResult<Value> {
        let h = self.metamethod(v, &self.names.tostring);
        if !h.is_nil() {
            return self.call1_for_script(h, vec![v.clone()]);
        }
        Ok(match v {
            Value::Str(_) => v.clone(),
            other => Value::str(&other.to_display()),
        })
    }

    /// `operand_name(0)` and `operand_name(1)` name the left and right operands, and are only asked
    /// for when the operation fails.
    pub(super) fn arith_slow(
        &mut self,
        op: u32,
        a: &Value,
        b: &Value,
        operand_name: impl FnOnce(usize) -> Option<String>,
    ) -> LResult<Value> {
        if let (Some(x), Some(y)) = (a.to_num(), b.to_num()) {
            return Ok(Value::Num(arith_num(op, x, y)));
        }
        let name = match op {
            ADD => &self.names.add,
            SUB => &self.names.sub,
            MUL => &self.names.mul,
            DIV => &self.names.div,
            POW => &self.names.pow,
            _ => &self.names.unm,
        }
        .clone();
        let mut h = self.metamethod(a, &name);
        if h.is_nil() {
            h = self.metamethod(b, &name);
        }
        if h.is_nil() {
            let left = a.to_num().is_none();
            let bad = if left { a } else { b };
            let what = describe_bad(operand_name(usize::from(!left)), bad);
            return Err(self.rt_error(format!("attempt to perform arithmetic on {what}")));
        }
        self.call1_for_script(h, vec![a.clone(), b.clone()])
    }

    pub fn equals(&mut self, a: &Value, b: &Value) -> LResult<bool> {
        if a.raw_eq(b) {
            return Ok(true);
        }
        let same_kind = matches!(
            (a, b),
            (Value::Table(_), Value::Table(_)) | (Value::Userdata(_), Value::Userdata(_))
        );
        if !same_kind {
            return Ok(false);
        }
        let h = self.metamethod(a, &self.names.eq);
        if h.is_nil() {
            return Ok(false);
        }
        let h2 = self.metamethod(b, &self.names.eq);
        if !h.raw_eq(&h2) {
            return Ok(false);
        }
        Ok(self
            .call1_for_script(h, vec![a.clone(), b.clone()])?
            .truthy())
    }

    pub(super) fn compare_error(&self, a: &Value, b: &Value) -> Throw {
        let (x, y) = (a.type_name(), b.type_name());
        if x == y {
            self.rt_error(format!("attempt to compare two {x} values"))
        } else {
            self.rt_error(format!("attempt to compare {x} with {y}"))
        }
    }

    pub fn less_than(&mut self, a: &Value, b: &Value) -> LResult<bool> {
        match (a, b) {
            (Value::Num(x), Value::Num(y)) => Ok(x < y),
            (Value::Str(x), Value::Str(y)) => Ok(x < y),
            _ => {
                let mut h = self.metamethod(a, &self.names.lt);
                if h.is_nil() {
                    h = self.metamethod(b, &self.names.lt);
                }
                if h.is_nil() {
                    return Err(self.compare_error(a, b));
                }
                Ok(self
                    .call1_for_script(h, vec![a.clone(), b.clone()])?
                    .truthy())
            }
        }
    }

    pub fn less_equal(&mut self, a: &Value, b: &Value) -> LResult<bool> {
        match (a, b) {
            (Value::Num(x), Value::Num(y)) => Ok(x <= y),
            (Value::Str(x), Value::Str(y)) => Ok(x <= y),
            _ => {
                let mut h = self.metamethod(a, &self.names.le);
                if h.is_nil() {
                    h = self.metamethod(b, &self.names.le);
                }
                if !h.is_nil() {
                    return Ok(self
                        .call1_for_script(h, vec![a.clone(), b.clone()])?
                        .truthy());
                }
                // fall back on `not (b < a)`
                let mut h = self.metamethod(b, &self.names.lt);
                if h.is_nil() {
                    h = self.metamethod(a, &self.names.lt);
                }
                if h.is_nil() {
                    return Err(self.compare_error(a, b));
                }
                Ok(!self
                    .call1_for_script(h, vec![b.clone(), a.clone()])?
                    .truthy())
            }
        }
    }

    /// `operand_name(k)` names `vals[k]`, and is only asked for when the concatenation fails.
    pub fn concat(
        &mut self,
        vals: &[Value],
        operand_name: &dyn Fn(usize) -> Option<String>,
    ) -> LResult<Value> {
        if vals
            .iter()
            .all(|v| matches!(v, Value::Str(_) | Value::Num(_)))
        {
            let mut out = Vec::new();
            for v in vals {
                match v {
                    Value::Str(s) => out.extend_from_slice(s),
                    other => out.extend_from_slice(other.to_display().as_bytes()),
                }
            }
            return Ok(Value::bytes(&out));
        }
        let mut acc = vals[vals.len() - 1].clone();
        // the index in `vals` of `acc` while it is still that operand, which only the first step has
        let mut acc_index = Some(vals.len() - 1);
        for i in (0..vals.len() - 1).rev() {
            let l = &vals[i];
            let acc_index = acc_index.take();
            acc = if matches!(l, Value::Str(_) | Value::Num(_))
                && matches!(acc, Value::Str(_) | Value::Num(_))
            {
                self.concat(&[l.clone(), acc], &|_| None)?
            } else {
                let mut h = self.metamethod(l, &self.names.concat);
                if h.is_nil() {
                    h = self.metamethod(&acc, &self.names.concat);
                }
                if h.is_nil() {
                    let (bad, index) = if matches!(l, Value::Str(_) | Value::Num(_)) {
                        (&acc, acc_index)
                    } else {
                        (l, Some(i))
                    };
                    let what = describe_bad(index.and_then(operand_name), bad);
                    return Err(self.rt_error(format!("attempt to concatenate {what}")));
                }
                self.call1_for_script(h, vec![l.clone(), acc])?
            };
        }
        Ok(acc)
    }
}

/// "a nil value", or with the operand's name "global `x' (a nil value)" when it is known.
fn describe_bad(name: Option<String>, bad: &Value) -> String {
    match name {
        Some(name) => format!("{name} (a {} value)", bad.type_name()),
        None => format!("a {} value", bad.type_name()),
    }
}

pub(super) fn arith_num(op: u32, x: f32, y: f32) -> f32 {
    match op {
        ADD => x + y,
        SUB => x - y,
        MUL => x * y,
        DIV => x / y,
        _ => f64::from(x).powf(f64::from(y)) as f32,
    }
}

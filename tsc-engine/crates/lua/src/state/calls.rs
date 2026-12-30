//! The stack and call frames: growing the stack, upvalues, and calling a function.

use super::*;

impl Lua {
    pub(super) fn ensure(&mut self, n: usize) -> LResult<()> {
        if n > self.ex.stack.len() {
            if n > MAX_STACK {
                return Err(self.rt_error("stack overflow"));
            }
            self.ex.stack.resize(n + 64, Value::Nil);
        }
        Ok(())
    }

    /// The value of slot `idx` on the stack of thread `owner` (None: the main thread). The
    /// thread is the running one, one that resumed it, or a suspended coroutine.
    pub(super) fn upval_get(&self, owner: &Option<Rc<Coroutine>>, idx: usize) -> Value {
        if same_thread(owner, &self.current) {
            return self.ex.stack[idx].clone();
        }
        if let Some((_, ex)) = self.parents.iter().find(|(t, _)| same_thread(t, owner)) {
            return ex.stack[idx].clone();
        }
        let co = owner.as_ref().expect("open upvalue of an unknown thread");
        let st = co.st.borrow();
        st.exec.stack[idx].clone()
    }

    /// Set slot `idx` on the stack of thread `owner`, as `upval_get` finds it.
    pub(super) fn upval_set(&mut self, owner: &Option<Rc<Coroutine>>, idx: usize, v: Value) {
        if same_thread(owner, &self.current) {
            self.ex.stack[idx] = v;
            return;
        }
        if let Some((_, ex)) = self.parents.iter_mut().find(|(t, _)| same_thread(t, owner)) {
            ex.stack[idx] = v;
            return;
        }
        let co = owner.as_ref().expect("open upvalue of an unknown thread");
        let mut st = co.st.borrow_mut();
        st.exec.stack[idx] = v;
    }

    pub(super) fn frame_top(&self) -> usize {
        self.ex
            .frames
            .last()
            .map(|f| f.base + f.cl.proto.max_stack as usize)
            .unwrap_or(0)
    }

    pub(super) fn find_upval(&mut self, idx: usize) -> UpRef {
        let open = &self.ex.open;
        let mut pos = open.len();
        while pos > 0 {
            match &*open[pos - 1].borrow() {
                Upval::Open { idx: i, .. } if *i == idx => return open[pos - 1].clone(),
                Upval::Open { idx: i, .. } if *i < idx => break,
                _ => {}
            }
            pos -= 1;
        }
        let owner = self.current.clone();
        let u = Rc::new(RefCell::new(Upval::Open { owner, idx }));
        self.ex.open.insert(pos, u.clone());
        u
    }

    pub(super) fn close_upvals(&mut self, level: usize) {
        while let Some(u) = self.ex.open.last() {
            let idx = match &*u.borrow() {
                Upval::Open { idx, .. } => *idx,
                Upval::Closed(_) => usize::MAX,
            };
            if idx != usize::MAX && idx < level {
                break;
            }
            let u = self.ex.open.pop().unwrap();
            if idx != usize::MAX {
                let v = self.ex.stack.get(idx).cloned().unwrap_or_default();
                *u.borrow_mut() = Upval::Closed(v);
            }
        }
    }

    pub(super) fn push_frame(
        &mut self,
        cl: Rc<Closure>,
        func: usize,
        nargs: usize,
        nresults: i32,
    ) -> LResult<()> {
        if self.ex.frames.len() >= MAX_FRAMES {
            return Err(self.rt_error("stack overflow"));
        }
        let p = cl.proto.clone();
        let base = func + 1;
        let np = p.num_params as usize;
        self.ensure(base + p.max_stack as usize + np + 8)?;
        // Compiled scripts of the game also have functions flagged 1 ("has arg") alone, whose
        // `arg` table sits in the first register after the parameters.
        if p.is_vararg & 3 != 0 {
            let extra: Vec<Value> = if nargs > np {
                self.ex.stack[base + np..base + nargs].to_vec()
            } else {
                vec![]
            };
            for i in nargs..np {
                self.ex.stack[base + i] = Value::Nil;
            }
            let mut t = Table::with_capacity(extra.len(), 1);
            let n = extra.len();
            for (i, v) in extra.into_iter().enumerate() {
                t.set_int(i + 1, v);
            }
            t.set_str("n", Value::Num(n as f32));
            self.ex.stack[base + np] = Value::Table(Rc::new(RefCell::new(t)));
        } else {
            for i in nargs..np {
                self.ex.stack[base + i] = Value::Nil;
            }
        }
        self.ex.frames.push(Frame {
            cl,
            func,
            base,
            pc: 0,
            nresults,
        });
        Ok(())
    }

    pub(super) fn place_results(
        &mut self,
        func: usize,
        rets: Vec<Value>,
        nres: i32,
    ) -> LResult<()> {
        if nres < 0 {
            self.ensure(func + rets.len() + 1)?;
            self.ex.ret_top = func + rets.len();
            for (i, v) in rets.into_iter().enumerate() {
                self.ex.stack[func + i] = v;
            }
        } else {
            let n = nres as usize;
            self.ensure(func + n + 1)?;
            let mut it = rets.into_iter();
            for i in 0..n {
                self.ex.stack[func + i] = it.next().unwrap_or(Value::Nil);
            }
        }
        Ok(())
    }

    /// Call any value with arguments and collect every result. Errors unwind the Lua stack.
    pub fn call(&mut self, f: Value, args: Vec<Value>) -> LResult<Vec<Value>> {
        if self.open_calls.running + 1 >= MAX_C_CALLS {
            // Native code is calling, so the error has no place in a script.
            return Err(Throw::msg(C_STACK_OVERFLOW));
        }
        self.call_counted(f, args)
    }

    /// As [`call`](Self::call), for calls the interpreter makes for the script, as of a metamethod.
    pub(super) fn call_for_script(&mut self, f: Value, args: Vec<Value>) -> LResult<Vec<Value>> {
        if self.open_calls.running + 1 >= MAX_C_CALLS {
            return Err(self.rt_error(C_STACK_OVERFLOW));
        }
        self.call_counted(f, args)
    }

    fn call_counted(&mut self, f: Value, args: Vec<Value>) -> LResult<Vec<Value>> {
        self.open_calls.running += 1;
        let result = self.call_uncounted(f, args);
        self.open_calls.running -= 1;
        result
    }

    /// Goes on in the state of another script, which has `open` calls open. Returns those of the
    /// state left, to go back to in the same way.
    pub fn switch_state(&mut self, open: OpenCalls) -> OpenCalls {
        std::mem::replace(&mut self.open_calls, open)
    }

    /// As [`call`](Self::call), for calls a script itself makes, which the game does not count.
    pub(super) fn call_uncounted(&mut self, f: Value, args: Vec<Value>) -> LResult<Vec<Value>> {
        stacker::maybe_grow(LEAST_STACK, MORE_STACK, || self.call_here(f, args))
    }

    fn call_here(&mut self, f: Value, mut args: Vec<Value>) -> LResult<Vec<Value>> {
        if self.c_depth >= MAX_C_DEPTH {
            return Err(self.rt_error(C_STACK_OVERFLOW));
        }
        if self.c_depth == 0 {
            self.trace = None;
        }
        let mut f = f;
        for _ in 0..8 {
            match &f {
                Value::Native(n) => {
                    let n = n.clone();
                    self.c_depth += 1;
                    let r = (n.f)(self, args);
                    self.c_depth -= 1;
                    // A yield through a C call is an error, as in Lua 5.0.
                    return match r {
                        Err(Throw::Yield(_)) => Err(Throw::msg(YIELD_ACROSS_C)),
                        r => r,
                    };
                }
                Value::Func(cl) => {
                    let cl = cl.clone();
                    let top = self.frame_top();
                    let depth = self.ex.frames.len();
                    self.ensure(top + args.len() + 2)?;
                    let nargs = args.len();
                    for (i, a) in args.into_iter().enumerate() {
                        self.ex.stack[top + 1 + i] = a;
                    }
                    self.push_frame(cl, top, nargs, -1)?;
                    self.c_depth += 1;
                    let r = self.execute(depth);
                    self.c_depth -= 1;
                    return match r {
                        Ok(()) => Ok(self.ex.stack[top..self.ex.ret_top].to_vec()),
                        Err(e) => {
                            if matches!(e, Throw::Error(_)) {
                                self.record_trace(depth);
                            }
                            self.ex.frames.truncate(depth);
                            self.close_upvals(top);
                            Err(match e {
                                Throw::Yield(_) => Throw::msg(YIELD_ACROSS_C),
                                e => e,
                            })
                        }
                    };
                }
                other => {
                    let h = self.metamethod(other, &self.names.call);
                    if h.is_nil() {
                        return Err(
                            self.rt_error(format!("attempt to call a {} value", other.type_name()))
                        );
                    }
                    args.insert(0, f.clone());
                    f = h;
                }
            }
        }
        Err(self.rt_error("'__call' chain too long"))
    }

    /// The first result of [`call_for_script`](Self::call_for_script).
    pub(super) fn call1_for_script(&mut self, f: Value, args: Vec<Value>) -> LResult<Value> {
        let results = self.call_for_script(f, args)?;
        Ok(results.into_iter().next().unwrap_or(Value::Nil))
    }

    pub fn call1(&mut self, f: Value, args: Vec<Value>) -> LResult<Value> {
        Ok(self.call(f, args)?.into_iter().next().unwrap_or(Value::Nil))
    }
}

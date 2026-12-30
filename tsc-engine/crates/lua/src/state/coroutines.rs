//! Coroutines: creating, finding the running one, and resuming.

use super::*;

impl Lua {
    pub fn new_coroutine(&mut self, f: Value) -> Value {
        Value::Thread(Rc::new(Coroutine {
            st: RefCell::new(CoState {
                status: CoStatus::Suspended,
                exec: Exec::default(),
                entry: f,
                started: false,
                pending: None,
            }),
        }))
    }

    pub fn current_coroutine(&self) -> Option<Rc<Coroutine>> {
        self.current.clone()
    }

    /// Whether a native function that is running may return [`Throw::Yield`]: a coroutine called
    /// it, with no other native call in between.
    pub fn can_yield(&self) -> bool {
        self.current.is_some() && self.c_depth == self.resumed_at + 1
    }

    /// Resume `co`. Ok = values yielded or returned; Err = the error that killed it.
    pub fn resume(&mut self, co: &Rc<Coroutine>, args: Vec<Value>) -> Result<Vec<Value>, Value> {
        {
            let st = co.st.borrow();
            match st.status {
                CoStatus::Suspended => {}
                CoStatus::Dead => return Err(Value::str("cannot resume dead coroutine")),
                _ => return Err(Value::str("cannot resume non-suspended coroutine")),
            }
        }
        if self.c_depth >= MAX_C_DEPTH {
            return Err(Value::str("C stack overflow"));
        }
        let prev = self.current.take();
        if let Some(p) = &prev {
            p.st.borrow_mut().status = CoStatus::Normal;
        }
        let caller = std::mem::replace(&mut self.ex, std::mem::take(&mut co.st.borrow_mut().exec));
        self.parents.push((prev.clone(), caller));
        self.current = Some(co.clone());
        co.st.borrow_mut().status = CoStatus::Running;
        self.c_depth += 1;
        let resumed_at = std::mem::replace(&mut self.resumed_at, self.c_depth);

        let (started, entry, pending) = {
            let st = co.st.borrow();
            (st.started, st.entry.clone(), st.pending)
        };
        co.st.borrow_mut().started = true;
        let result: LResult<Vec<Value>> = (|| {
            if !started {
                match &entry {
                    Value::Func(cl) => {
                        self.ensure(args.len() + 2)?;
                        let n = args.len();
                        for (i, a) in args.into_iter().enumerate() {
                            self.ex.stack[1 + i] = a;
                        }
                        self.push_frame(cl.clone(), 0, n, -1)?;
                        self.execute(0)?;
                        Ok(self.ex.stack[0..self.ex.ret_top].to_vec())
                    }
                    other => self.call(other.clone(), args),
                }
            } else {
                let (func, nres) = pending.unwrap_or((0, -1));
                self.place_results(func, args, nres)?;
                self.execute(0)?;
                Ok(self.ex.stack[0..self.ex.ret_top].to_vec())
            }
        })();

        self.resumed_at = resumed_at;
        self.c_depth -= 1;
        let out = match result {
            Ok(v) => {
                self.close_upvals(0);
                co.st.borrow_mut().status = CoStatus::Dead;
                Ok(v)
            }
            Err(Throw::Yield(v)) => {
                co.st.borrow_mut().status = CoStatus::Suspended;
                Ok(v)
            }
            Err(Throw::Error(e)) => {
                // a dead coroutine's locals live on in the closures that captured them
                self.close_upvals(0);
                // the frames kept so far belong to the coroutine's stack, not the caller's
                self.clear_traceback();
                co.st.borrow_mut().status = CoStatus::Dead;
                Err(e)
            }
        };
        let (_, caller) = self.parents.pop().expect("resume without a caller");
        let finished = std::mem::replace(&mut self.ex, caller);
        co.st.borrow_mut().exec = finished;
        self.current = prev;
        if let Some(p) = &self.current {
            p.st.borrow_mut().status = CoStatus::Running;
        }
        out
    }
}

//! The interpreter: stack, call frames, metamethods and the bytecode loop.

use std::cell::RefCell;
use std::rc::Rc;

use crate::opcode::*;
use crate::table::Table;
use crate::value::*;

const MAX_FRAMES: usize = 8000;
const MAX_C_DEPTH: usize = 160;
const MAX_STACK: usize = 1 << 20;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CoStatus {
    Suspended,
    Running,
    Normal,
    Dead,
}

pub struct Frame {
    pub cl: Rc<Closure>,
    pub func: usize,
    pub base: usize,
    pub pc: usize,
    pub nresults: i32,
}

#[derive(Default)]
pub struct Exec {
    pub stack: Vec<Value>,
    pub frames: Vec<Frame>,
    pub open: Vec<UpRef>,
    ret_top: usize,
}

pub struct CoState {
    pub status: CoStatus,
    pub exec: Exec,
    pub entry: Value,
    pub started: bool,
    /// Where the results of the call that yielded go: (function slot, wanted results).
    pub pending: Option<(usize, i32)>,
}

pub struct Coroutine {
    pub st: RefCell<CoState>,
}

struct Names {
    index: Value,
    newindex: Value,
    call: Value,
    add: Value,
    sub: Value,
    mul: Value,
    div: Value,
    pow: Value,
    unm: Value,
    concat: Value,
    eq: Value,
    lt: Value,
    le: Value,
    tostring: Value,
}

pub type FileFinder = Box<dyn Fn(&str) -> Option<std::path::PathBuf>>;

/// How a state reads a script file by name.
pub type FileReader = Box<dyn Fn(&str) -> Option<Vec<u8>>>;

pub struct Lua {
    pub globals: TableRef,
    pub string_meta: Option<TableRef>,
    pub ex: Exec,
    names: Names,
    c_depth: usize,
    current: Option<Rc<Coroutine>>,
    /// Where `print` writes. Hosts can redirect it.
    pub out: Box<dyn FnMut(&str)>,
    pub rng: u64,
    next_fn: Value,
    /// How `loadfile`, `dofile` and `require` find files. None: they fail.
    pub read_file: Option<FileReader>,
    /// Where `io.open` and `io.lines` look for a file they are to read. None, or no answer:
    /// the name as given. Writing always uses the name as given.
    pub find_file: Option<FileFinder>,
}

pub fn chunk_name_id(src: &str) -> String {
    if let Some(r) = src.strip_prefix('=') {
        r.chars().take(59).collect()
    } else if let Some(r) = src.strip_prefix('@') {
        if r.len() > 59 {
            format!("...{}", &r[r.len() - 56..])
        } else {
            r.to_string()
        }
    } else {
        let first = src.lines().next().unwrap_or("");
        let cut = first.len() < src.len() || first.len() > 40;
        let f: String = first.chars().take(40).collect();
        if cut {
            format!("[string \"{f}...\"]")
        } else {
            format!("[string \"{f}\"]")
        }
    }
}

impl Lua {
    /// A state with the standard libraries of the game's Lua 5.0 loaded.
    pub fn new() -> Lua {
        let mut l = Lua::bare();
        crate::stdlib::open_all(&mut l);
        l
    }

    /// A state with nothing in it, not even `print`.
    pub fn bare() -> Lua {
        let n = |s: &str| Value::str(s);
        let names = Names {
            index: n("__index"),
            newindex: n("__newindex"),
            call: n("__call"),
            add: n("__add"),
            sub: n("__sub"),
            mul: n("__mul"),
            div: n("__div"),
            pow: n("__pow"),
            unm: n("__unm"),
            concat: n("__concat"),
            eq: n("__eq"),
            lt: n("__lt"),
            le: n("__le"),
            tostring: n("__tostring"),
        };
        Lua {
            globals: Rc::new(RefCell::new(Table::new())),
            string_meta: None,
            ex: Exec::default(),
            names,
            c_depth: 0,
            current: None,
            out: Box::new(|s| println!("{s}")),
            rng: 0x2545F4914F6CDD1D,
            next_fn: Value::Nil,
            read_file: None,
            find_file: None,
        }
    }

    // ----- registration helpers -------------------------------------------------------

    pub fn native(
        &self,
        name: &'static str,
        f: impl Fn(&mut Lua, Vec<Value>) -> LResult<Vec<Value>> + 'static,
    ) -> Value {
        Value::Native(Rc::new(Native {
            name,
            f: Box::new(f),
        }))
    }

    pub fn set_global(&mut self, name: &str, v: Value) {
        self.globals.borrow_mut().set_str(name, v);
    }

    pub fn get_global(&self, name: &str) -> Value {
        self.globals.borrow().get_str(name)
    }

    pub fn register(
        &mut self,
        name: &'static str,
        f: impl Fn(&mut Lua, Vec<Value>) -> LResult<Vec<Value>> + 'static,
    ) {
        let v = self.native(name, f);
        self.set_global(name, v);
    }

    pub fn set_next(&mut self, f: Value) {
        self.next_fn = f;
    }

    // ----- loading --------------------------------------------------------------------

    /// Compile (source) or undump (precompiled) a chunk into a function value.
    pub fn load(&mut self, bytes: &[u8], chunk_name: &str) -> Result<Value, String> {
        let proto = if crate::undump::is_compiled(bytes) {
            crate::undump::undump(bytes, chunk_name)?
        } else {
            let src = String::from_utf8_lossy(bytes);
            let src = src
                .strip_prefix('#')
                .map(|s| s.split_once('\n').map(|x| x.1).unwrap_or(""))
                .unwrap_or(&src);
            crate::compiler::compile(src, chunk_name)?
        };
        Ok(Value::Func(Rc::new(Closure {
            proto,
            upvals: vec![],
        })))
    }

    // ----- errors ---------------------------------------------------------------------

    fn where_(&self, level: usize) -> String {
        if level == 0 || level > self.ex.frames.len() {
            return String::new();
        }
        let f = &self.ex.frames[self.ex.frames.len() - level];
        let p = &f.cl.proto;
        match p.lines.get(f.pc.saturating_sub(1)) {
            Some(l) => format!("{}:{}: ", chunk_name_id(&p.source), l),
            None => format!("{}: ", chunk_name_id(&p.source)),
        }
    }

    /// An error carrying the position of Lua code `level` frames up (1 = the running function).
    pub fn error_at(&self, level: usize, msg: &str) -> Throw {
        Throw::msg(format!("{}{}", self.where_(level), msg))
    }

    pub fn rt_error(&self, msg: impl AsRef<str>) -> Throw {
        self.error_at(1, msg.as_ref())
    }

    // ----- metatables -----------------------------------------------------------------

    pub fn metatable(&self, v: &Value) -> Option<TableRef> {
        match v {
            Value::Table(t) => t.borrow().meta.clone(),
            Value::Userdata(u) => u.meta.borrow().clone(),
            Value::Str(_) => self.string_meta.clone(),
            _ => None,
        }
    }

    fn metamethod(&self, v: &Value, name: &Value) -> Value {
        match self.metatable(v) {
            Some(m) => m.borrow().get(name),
            None => Value::Nil,
        }
    }

    // ----- indexing -------------------------------------------------------------------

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
                let r = self.call(h, vec![cur, k.clone()])?;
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
                self.call(h, vec![cur, k, v])?;
                return Ok(());
            }
            cur = h;
        }
        Err(self.rt_error("loop in settable"))
    }

    // ----- stack ----------------------------------------------------------------------

    fn ensure(&mut self, n: usize) -> LResult<()> {
        if n > self.ex.stack.len() {
            if n > MAX_STACK {
                return Err(self.rt_error("stack overflow"));
            }
            self.ex.stack.resize(n + 64, Value::Nil);
        }
        Ok(())
    }

    fn frame_top(&self) -> usize {
        self.ex
            .frames
            .last()
            .map(|f| f.base + f.cl.proto.max_stack as usize)
            .unwrap_or(0)
    }

    fn find_upval(&mut self, idx: usize) -> UpRef {
        let open = &self.ex.open;
        let mut pos = open.len();
        while pos > 0 {
            match &*open[pos - 1].borrow() {
                Upval::Open(i) if *i == idx => return open[pos - 1].clone(),
                Upval::Open(i) if *i < idx => break,
                _ => {}
            }
            pos -= 1;
        }
        let u = Rc::new(RefCell::new(Upval::Open(idx)));
        self.ex.open.insert(pos, u.clone());
        u
    }

    fn close_upvals(&mut self, level: usize) {
        while let Some(u) = self.ex.open.last() {
            let idx = match &*u.borrow() {
                Upval::Open(i) => *i,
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

    fn push_frame(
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

    fn place_results(&mut self, func: usize, rets: Vec<Value>, nres: i32) -> LResult<()> {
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

    // ----- calling from Rust ----------------------------------------------------------

    /// Call any value with arguments and collect every result. Errors unwind the Lua stack.
    pub fn call(&mut self, f: Value, mut args: Vec<Value>) -> LResult<Vec<Value>> {
        if self.c_depth >= MAX_C_DEPTH {
            return Err(self.rt_error("C stack overflow"));
        }
        let mut f = f;
        for _ in 0..8 {
            match &f {
                Value::Native(n) => {
                    let n = n.clone();
                    self.c_depth += 1;
                    let r = (n.f)(self, args);
                    self.c_depth -= 1;
                    return r;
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
                            self.ex.frames.truncate(depth);
                            self.close_upvals(top);
                            Err(match e {
                                Throw::Yield(_) => {
                                    Throw::msg("attempt to yield across a call boundary")
                                }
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

    pub fn call1(&mut self, f: Value, args: Vec<Value>) -> LResult<Value> {
        Ok(self.call(f, args)?.into_iter().next().unwrap_or(Value::Nil))
    }

    // ----- conversions ----------------------------------------------------------------

    pub fn tostring(&mut self, v: &Value) -> LResult<Value> {
        let h = self.metamethod(v, &self.names.tostring);
        if !h.is_nil() {
            return self.call1(h, vec![v.clone()]);
        }
        Ok(match v {
            Value::Str(_) => v.clone(),
            other => Value::str(&other.to_display()),
        })
    }

    // ----- arithmetic and comparison --------------------------------------------------

    fn arith_slow(&mut self, op: u32, a: &Value, b: &Value) -> LResult<Value> {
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
            let bad = if a.to_num().is_none() { a } else { b };
            return Err(self.rt_error(format!(
                "attempt to perform arithmetic on a {} value",
                bad.type_name()
            )));
        }
        self.call1(h, vec![a.clone(), b.clone()])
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
        Ok(self.call1(h, vec![a.clone(), b.clone()])?.truthy())
    }

    fn compare_error(&self, a: &Value, b: &Value) -> Throw {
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
                Ok(self.call1(h, vec![a.clone(), b.clone()])?.truthy())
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
                    return Ok(self.call1(h, vec![a.clone(), b.clone()])?.truthy());
                }
                // fall back on `not (b < a)`
                let mut h = self.metamethod(b, &self.names.lt);
                if h.is_nil() {
                    h = self.metamethod(a, &self.names.lt);
                }
                if h.is_nil() {
                    return Err(self.compare_error(a, b));
                }
                Ok(!self.call1(h, vec![b.clone(), a.clone()])?.truthy())
            }
        }
    }

    pub fn concat(&mut self, vals: &[Value]) -> LResult<Value> {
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
        for i in (0..vals.len() - 1).rev() {
            let l = &vals[i];
            acc = if matches!(l, Value::Str(_) | Value::Num(_))
                && matches!(acc, Value::Str(_) | Value::Num(_))
            {
                self.concat(&[l.clone(), acc])?
            } else {
                let mut h = self.metamethod(l, &self.names.concat);
                if h.is_nil() {
                    h = self.metamethod(&acc, &self.names.concat);
                }
                if h.is_nil() {
                    let bad = if matches!(l, Value::Str(_) | Value::Num(_)) {
                        &acc
                    } else {
                        l
                    };
                    return Err(self.rt_error(format!(
                        "attempt to concatenate a {} value",
                        bad.type_name()
                    )));
                }
                self.call1(h, vec![l.clone(), acc])?
            };
        }
        Ok(acc)
    }

    // ----- the bytecode loop ----------------------------------------------------------

    fn execute(&mut self, stop: usize) -> LResult<()> {
        'frames: loop {
            let fi = self.ex.frames.len() - 1;
            let cl = self.ex.frames[fi].cl.clone();
            let base = self.ex.frames[fi].base;
            let mut pc = self.ex.frames[fi].pc;
            let p: &Proto = &cl.proto;

            macro_rules! save {
                () => {
                    self.ex.frames[fi].pc = pc
                };
            }
            macro_rules! reg {
                ($x:expr) => {
                    self.ex.stack[base + $x]
                };
            }
            macro_rules! rk {
                ($x:expr) => {{
                    let x = $x;
                    if x >= MAXSTACK as usize {
                        &p.k[x - MAXSTACK as usize]
                    } else {
                        &self.ex.stack[base + x]
                    }
                }};
            }
            // jump taken by the instruction that follows a test
            macro_rules! do_jump {
                () => {{
                    let j = p.code[pc];
                    pc = (pc as i64 + 1 + i64::from(sbx(j))) as usize;
                }};
            }

            loop {
                let i = p.code[pc];
                pc += 1;
                let a = a(i);
                match op(i) {
                    MOVE => {
                        let v = reg!(b(i)).clone();
                        reg!(a) = v;
                    }
                    LOADK => reg!(a) = p.k[bx(i)].clone(),
                    LOADBOOL => {
                        reg!(a) = Value::Bool(b(i) != 0);
                        if c(i) != 0 {
                            pc += 1;
                        }
                    }
                    LOADNIL => {
                        for r in a..=b(i) {
                            reg!(r) = Value::Nil;
                        }
                    }
                    GETUPVAL => {
                        let v = match &*cl.upvals[b(i)].borrow() {
                            Upval::Open(idx) => self.ex.stack[*idx].clone(),
                            Upval::Closed(v) => v.clone(),
                        };
                        reg!(a) = v;
                    }
                    SETUPVAL => {
                        let v = reg!(a).clone();
                        let mut u = cl.upvals[b(i)].borrow_mut();
                        match &mut *u {
                            Upval::Open(idx) => self.ex.stack[*idx] = v,
                            Upval::Closed(c) => *c = v,
                        }
                    }
                    GETGLOBAL => {
                        let k = &p.k[bx(i)];
                        let fast = self.globals.borrow().get(k);
                        let v = if fast.is_nil() && self.globals.borrow().meta.is_some() {
                            save!();
                            let g = Value::Table(self.globals.clone());
                            self.index(&g, k)?
                        } else {
                            fast
                        };
                        reg!(a) = v;
                    }
                    SETGLOBAL => {
                        let v = reg!(a).clone();
                        let k = p.k[bx(i)].clone();
                        if self.globals.borrow().meta.is_some() {
                            save!();
                            let g = Value::Table(self.globals.clone());
                            self.set_index(&g, k, v)?;
                        } else {
                            let _ = self.globals.borrow_mut().set(k, v);
                        }
                    }
                    GETTABLE => {
                        let key = rk!(c(i)).clone();
                        let fast = match &reg!(b(i)) {
                            Value::Table(t) => {
                                let v = t.borrow().get(&key);
                                if v.is_nil() && t.borrow().meta.is_some() {
                                    None
                                } else {
                                    Some(v)
                                }
                            }
                            _ => None,
                        };
                        let v = match fast {
                            Some(v) => v,
                            None => {
                                save!();
                                let t = reg!(b(i)).clone();
                                self.index(&t, &key)?
                            }
                        };
                        reg!(a) = v;
                    }
                    SETTABLE => {
                        let key = rk!(b(i)).clone();
                        let val = rk!(c(i)).clone();
                        let done = match &reg!(a) {
                            Value::Table(t) if t.borrow().meta.is_none() => {
                                save!();
                                t.borrow_mut()
                                    .set(key.clone(), val.clone())
                                    .map_err(|e| self.rt_error(e))?;
                                true
                            }
                            _ => false,
                        };
                        if !done {
                            save!();
                            let t = reg!(a).clone();
                            self.set_index(&t, key, val)?;
                        }
                    }
                    NEWTABLE => {
                        let t = Table::with_capacity(b(i), 1usize << c(i).min(8));
                        reg!(a) = Value::Table(Rc::new(RefCell::new(t)));
                    }
                    SELF => {
                        let obj = reg!(b(i)).clone();
                        let key = rk!(c(i)).clone();
                        save!();
                        let f = self.index(&obj, &key)?;
                        reg!(a + 1) = obj;
                        reg!(a) = f;
                    }
                    o @ (ADD | SUB | MUL | DIV | POW) => {
                        let fast = match (rk!(b(i)), rk!(c(i))) {
                            (Value::Num(x), Value::Num(y)) => Some(arith_num(o, *x, *y)),
                            _ => None,
                        };
                        let v = match fast {
                            Some(n) => Value::Num(n),
                            None => {
                                save!();
                                let (x, y) = (rk!(b(i)).clone(), rk!(c(i)).clone());
                                self.arith_slow(o, &x, &y)?
                            }
                        };
                        reg!(a) = v;
                    }
                    UNM => {
                        let v = match &reg!(b(i)) {
                            Value::Num(x) => Value::Num(-*x),
                            other => {
                                save!();
                                let x = other.clone();
                                match x.to_num() {
                                    Some(n) => Value::Num(-n),
                                    None => {
                                        let h = self.metamethod(&x, &self.names.unm);
                                        if h.is_nil() {
                                            return Err(self.rt_error(format!(
                                                "attempt to perform arithmetic on a {} value",
                                                x.type_name()
                                            )));
                                        }
                                        self.call1(h, vec![x.clone(), x])?
                                    }
                                }
                            }
                        };
                        reg!(a) = v;
                    }
                    NOT => {
                        let v = !reg!(b(i)).truthy();
                        reg!(a) = Value::Bool(v);
                    }
                    CONCAT => {
                        save!();
                        let vals: Vec<Value> = self.ex.stack[base + b(i)..=base + c(i)].to_vec();
                        let v = self.concat(&vals)?;
                        reg!(a) = v;
                    }
                    JMP => pc = (pc as i64 + i64::from(sbx(i))) as usize,
                    EQ => {
                        let (x, y) = (rk!(b(i)).clone(), rk!(c(i)).clone());
                        save!();
                        let r = self.equals(&x, &y)?;
                        if r != (a != 0) { pc += 1 } else { do_jump!() }
                    }
                    LT => {
                        let (x, y) = (rk!(b(i)).clone(), rk!(c(i)).clone());
                        save!();
                        let r = self.less_than(&x, &y)?;
                        if r != (a != 0) { pc += 1 } else { do_jump!() }
                    }
                    LE => {
                        let (x, y) = (rk!(b(i)).clone(), rk!(c(i)).clone());
                        save!();
                        let r = self.less_equal(&x, &y)?;
                        if r != (a != 0) { pc += 1 } else { do_jump!() }
                    }
                    TEST => {
                        let v = reg!(b(i)).clone();
                        if v.truthy() != (c(i) != 0) {
                            pc += 1;
                        } else {
                            reg!(a) = v;
                            do_jump!();
                        }
                    }
                    o @ (CALL | TAILCALL) => {
                        save!();
                        let func = base + a;
                        let nargs = if b(i) != 0 {
                            b(i) - 1
                        } else {
                            self.ex.ret_top - func - 1
                        };
                        let nres = if o == TAILCALL { -1 } else { c(i) as i32 - 1 };
                        match self.ex.stack[func].clone() {
                            Value::Func(ncl) => {
                                if o == TAILCALL {
                                    self.close_upvals(base);
                                    let dest = self.ex.frames[fi].func;
                                    let wanted = self.ex.frames[fi].nresults;
                                    for k in 0..=nargs {
                                        let v = self.ex.stack[func + k].clone();
                                        self.ex.stack[dest + k] = v;
                                    }
                                    self.ex.frames.pop();
                                    self.push_frame(ncl, dest, nargs, wanted)?;
                                } else {
                                    self.push_frame(ncl, func, nargs, nres)?;
                                }
                                continue 'frames;
                            }
                            Value::Native(n) => {
                                let args: Vec<Value> =
                                    self.ex.stack[func + 1..func + 1 + nargs].to_vec();
                                self.c_depth += 1;
                                let r = (n.f)(self, args);
                                self.c_depth -= 1;
                                match r {
                                    Ok(rets) => self.place_results(func, rets, nres)?,
                                    Err(Throw::Yield(v)) => {
                                        if let Some(co) = &self.current {
                                            co.st.borrow_mut().pending = Some((func, nres));
                                        }
                                        return Err(Throw::Yield(v));
                                    }
                                    Err(e) => return Err(e),
                                }
                            }
                            other => {
                                let args: Vec<Value> =
                                    self.ex.stack[func + 1..func + 1 + nargs].to_vec();
                                let rets = self.call(other, args)?;
                                self.place_results(func, rets, nres)?;
                            }
                        }
                    }
                    RETURN => {
                        let first = base + a;
                        let n = if b(i) != 0 {
                            b(i) - 1
                        } else {
                            self.ex.ret_top - first
                        };
                        self.close_upvals(base);
                        let fr = self.ex.frames.pop().unwrap();
                        let dest = fr.func;
                        if fr.nresults < 0 {
                            for k in 0..n {
                                let v = std::mem::take(&mut self.ex.stack[first + k]);
                                self.ex.stack[dest + k] = v;
                            }
                            self.ex.ret_top = dest + n;
                        } else {
                            let want = fr.nresults as usize;
                            for k in 0..want {
                                let v = if k < n {
                                    std::mem::take(&mut self.ex.stack[first + k])
                                } else {
                                    Value::Nil
                                };
                                self.ex.stack[dest + k] = v;
                            }
                        }
                        if self.ex.frames.len() <= stop {
                            return Ok(());
                        }
                        continue 'frames;
                    }
                    FORLOOP => {
                        let (idx, lim, step) =
                            (reg!(a).to_num(), reg!(a + 1).to_num(), reg!(a + 2).to_num());
                        let (Some(idx), Some(lim), Some(step)) = (idx, lim, step) else {
                            save!();
                            let what = if reg!(a + 1).to_num().is_none() {
                                "limit"
                            } else if reg!(a + 2).to_num().is_none() {
                                "step"
                            } else {
                                "initial value"
                            };
                            return Err(self.rt_error(format!("`for' {what} must be a number")));
                        };
                        let idx = idx + step;
                        if if step > 0.0 { idx <= lim } else { idx >= lim } {
                            pc = (pc as i64 + i64::from(sbx(i))) as usize;
                            reg!(a) = Value::Num(idx);
                            reg!(a + 3) = Value::Num(idx);
                        }
                    }
                    TFORPREP => {
                        if let Value::Table(_) = &reg!(a) {
                            let t = reg!(a).clone();
                            reg!(a + 1) = t;
                            reg!(a) = self.next_fn.clone();
                        }
                        pc = (pc as i64 + i64::from(sbx(i))) as usize;
                    }
                    TFORLOOP => {
                        save!();
                        let f = reg!(a).clone();
                        let args = vec![reg!(a + 1).clone(), reg!(a + 2).clone()];
                        let rets = self.call(f, args)?;
                        let mut it = rets.into_iter();
                        for k in 0..=c(i) {
                            reg!(a + 2 + k) = it.next().unwrap_or(Value::Nil);
                        }
                        if !reg!(a + 2).is_nil() {
                            do_jump!();
                        } else {
                            pc += 1;
                        }
                    }
                    SETLIST | SETLISTO => {
                        let n = bx(i);
                        let fpf = FPF as usize;
                        let count = if op(i) == SETLISTO {
                            self.ex.ret_top - (base + a) - 1
                        } else {
                            n % fpf + 1
                        };
                        let off = n - n % fpf;
                        if let Value::Table(t) = &reg!(a) {
                            let mut t = t.borrow_mut();
                            for k in 1..=count {
                                t.set_int(off + k, self.ex.stack[base + a + k].clone());
                            }
                        }
                    }
                    CLOSE => self.close_upvals(base + a),
                    CLOSURE => {
                        let np = cl.proto.p[bx(i)].clone();
                        let mut ups = Vec::with_capacity(np.nups as usize);
                        for _ in 0..np.nups {
                            let pseudo = p.code[pc];
                            pc += 1;
                            if op(pseudo) == MOVE {
                                ups.push(self.find_upval(base + b(pseudo)));
                            } else {
                                ups.push(cl.upvals[b(pseudo)].clone());
                            }
                        }
                        reg!(a) = Value::Func(Rc::new(Closure {
                            proto: np,
                            upvals: ups,
                        }));
                    }
                    other => {
                        save!();
                        return Err(self.rt_error(format!("bad opcode {other}")));
                    }
                }
            }
        }
    }

    // ----- coroutines -----------------------------------------------------------------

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
        std::mem::swap(&mut self.ex, &mut co.st.borrow_mut().exec);
        self.current = Some(co.clone());
        co.st.borrow_mut().status = CoStatus::Running;
        self.c_depth += 1;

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

        self.c_depth -= 1;
        let out = match result {
            Ok(v) => {
                co.st.borrow_mut().status = CoStatus::Dead;
                Ok(v)
            }
            Err(Throw::Yield(v)) => {
                // closures made inside keep their own copy of what they captured
                self.close_upvals(0);
                co.st.borrow_mut().status = CoStatus::Suspended;
                Ok(v)
            }
            Err(Throw::Error(e)) => {
                co.st.borrow_mut().status = CoStatus::Dead;
                Err(e)
            }
        };
        std::mem::swap(&mut self.ex, &mut co.st.borrow_mut().exec);
        self.current = prev;
        if let Some(p) = &self.current {
            p.st.borrow_mut().status = CoStatus::Running;
        }
        out
    }
}

impl Default for Lua {
    fn default() -> Self {
        Lua::new()
    }
}

fn arith_num(op: u32, x: f32, y: f32) -> f32 {
    match op {
        ADD => x + y,
        SUB => x - y,
        MUL => x * y,
        DIV => x / y,
        _ => f64::from(x).powf(f64::from(y)) as f32,
    }
}

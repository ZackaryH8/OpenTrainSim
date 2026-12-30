//! The interpreter: stack, call frames, metamethods and the bytecode loop.
//!
//! The bytecode loop `execute` is here. The children: `calls` holds the stack and frames, `meta` the
//! metatables and operators, `coroutines` the coroutines, and `varname` the names in errors.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use crate::opcode::*;
use crate::table::Table;
use crate::value::*;

mod calls;
mod coroutines;
mod meta;
use meta::*;
mod traceback;
mod varname;

const MAX_FRAMES: usize = 8000;
/// A call that would be this many deep in one Lua thread fails (`LUAI_MAXCCALLS`).
const MAX_C_CALLS: usize = 200;
const C_STACK_OVERFLOW: &str = "C stack overflow";
/// How deep calls may be over all threads and scripts. The game has no such limit: its stack runs
/// out and it crashes.
const MAX_C_DEPTH: usize = 20_000;
/// Below this much stack left, a call gets [`MORE_STACK`] of its own.
const LEAST_STACK: usize = 256 << 10;
const MORE_STACK: usize = 4 << 20;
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

/// A file as it was read, and what it was compiled to.
type Compiled = (Vec<u8>, Rc<Proto>);

/// Compiled files by the name they were loaded under, with what each was compiled from. States that
/// share it hold one copy of a file that many of them load.
#[derive(Clone, Default)]
pub struct Chunks(Rc<RefCell<HashMap<String, Compiled>>>);

pub struct Lua {
    pub globals: TableRef,
    pub string_meta: Option<TableRef>,
    pub ex: Exec,
    names: Names,
    c_depth: usize,
    open_calls: OpenCalls,
    current: Option<Rc<Coroutine>>,
    /// The threads that resumed the running one, outermost (main thread) first, each with its
    /// stack. The running thread's own stack is `ex`.
    parents: Vec<(Option<Rc<Coroutine>>, Exec)>,
    /// Where `print` writes. Hosts can redirect it.
    pub out: Box<dyn FnMut(&str)>,
    pub rng: u64,
    next_fn: Value,
    /// What this state has compiled. Give several states the same one to share it.
    pub chunks: Chunks,
    /// How `loadfile`, `dofile` and `require` find files. None: they fail.
    pub read_file: Option<FileReader>,
    /// Where `io.open` and `io.lines` look for a file they are to read. None, or no answer:
    /// the name as given. Writing always uses the name as given.
    pub find_file: Option<FileFinder>,
    /// The frames of the last uncaught error, innermost first: (prototype, saved pc).
    trace: Option<traceback::Trace>,
}

/// How many calls from native code are open in the state a script has to itself in the game. The
/// game's library limits them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct OpenCalls {
    running: usize,
    /// Those of the main thread, while a coroutine runs.
    main: Option<usize>,
}

impl OpenCalls {
    /// As the main thread of the state has them, on which the host calls the script.
    pub fn of_main_thread(self) -> Self {
        Self {
            running: self.main.unwrap_or(self.running),
            main: None,
        }
    }

    /// A coroutine counts its own.
    fn in_coroutine(self) -> Self {
        Self {
            running: 0,
            main: self.of_main_thread().running.into(),
        }
    }
}

/// Whether two thread references name the same thread (None is the main thread).
pub fn same_thread(a: &Option<Rc<Coroutine>>, b: &Option<Rc<Coroutine>>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(x), Some(y)) => Rc::ptr_eq(x, y),
        _ => false,
    }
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

fn main_function(proto: Rc<Proto>) -> Value {
    Value::Func(Rc::new(Closure {
        proto,
        upvals: vec![],
    }))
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
            open_calls: OpenCalls::default(),
            current: None,
            parents: vec![],
            out: Box::new(|s| println!("{s}")),
            rng: 0x2545F4914F6CDD1D,
            next_fn: Value::Nil,
            chunks: Chunks::default(),
            read_file: None,
            find_file: None,
            trace: None,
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
        // Only files, which many scripts share. Text made up by a script is mostly run once.
        let is_file = chunk_name.starts_with('@');
        if is_file
            && let Some((from, proto)) = self.chunks.0.borrow().get(chunk_name)
            && from == bytes
        {
            return Ok(main_function(proto.clone()));
        }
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
        if is_file {
            let made = (bytes.to_vec(), proto.clone());
            self.chunks
                .0
                .borrow_mut()
                .insert(chunk_name.to_owned(), made);
        }
        Ok(main_function(proto))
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

    // ----- indexing -------------------------------------------------------------------

    // ----- stack ----------------------------------------------------------------------

    // ----- calling from Rust ----------------------------------------------------------

    // ----- conversions ----------------------------------------------------------------

    // ----- arithmetic and comparison --------------------------------------------------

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
                            Upval::Open { owner, idx } => self.upval_get(owner, *idx),
                            Upval::Closed(v) => v.clone(),
                        };
                        reg!(a) = v;
                    }
                    SETUPVAL => {
                        let v = reg!(a).clone();
                        let mut u = cl.upvals[b(i)].borrow_mut();
                        match &mut *u {
                            Upval::Open { owner, idx } => self.upval_set(owner, *idx, v),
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
                                self.index(&t, &key)
                                    .map_err(|e| self.name_failure(e, p, pc - 1, &t))?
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
                            self.set_index(&t, key, val)
                                .map_err(|e| self.name_failure(e, p, pc - 1, &t))?;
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
                        let f = self
                            .index(&obj, &key)
                            .map_err(|e| self.name_failure(e, p, pc - 1, &obj))?;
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
                                let regs = [b(i), c(i)].map(varname::register);
                                self.arith_slow(o, &x, &y, |side| {
                                    varname::operand(p, pc - 1, regs[side])
                                })?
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
                                            let name = varname::operand(p, pc - 1, Some(b(i)));
                                            let what = match name {
                                                Some(name) => {
                                                    format!("{name} (a {} value)", x.type_name())
                                                }
                                                None => format!("a {} value", x.type_name()),
                                            };
                                            return Err(self.rt_error(format!(
                                                "attempt to perform arithmetic on {what}"
                                            )));
                                        }
                                        self.call1_for_script(h, vec![x.clone(), x])?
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
                        let v =
                            self.concat(&vals, &|k| varname::operand(p, pc - 1, Some(b(i) + k)))?;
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
                                let rets = self
                                    .call_uncounted(other.clone(), args)
                                    .map_err(|e| self.name_failure(e, p, pc - 1, &other))?;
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
                        let rets = self.call_for_script(f, args)?;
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
}

impl Default for Lua {
    fn default() -> Self {
        Lua::new()
    }
}

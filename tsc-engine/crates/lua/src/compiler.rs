//! Syntax tree → Lua 5.0 bytecode, using the same instruction idioms as `luac`.

use std::collections::HashMap;
use std::rc::Rc;

use crate::opcode::*;
use crate::parser::*;
use crate::value::{Proto, Value};

type R<T> = Result<T, String>;

struct LocalVar {
    name: String,
    reg: usize,
    block: usize,
}

struct BlockInfo {
    is_loop: bool,
    has_upval: bool,
    breaks: Vec<usize>,
    start_free: usize,
    nvars: usize,
}

struct UpDesc {
    name: String,
    from_local: bool,
    idx: usize,
}

#[derive(Hash, PartialEq, Eq)]
enum KKey {
    Nil,
    Num(u32),
    Str(Vec<u8>),
}

struct Fs {
    code: Vec<u32>,
    lines: Vec<i32>,
    k: Vec<Value>,
    kmap: HashMap<KKey, usize>,
    protos: Vec<Rc<Proto>>,
    vars: Vec<LocalVar>,
    blocks: Vec<BlockInfo>,
    free: usize,
    max: usize,
    ups: Vec<UpDesc>,
    line: i32,
}

#[derive(Clone, Copy)]
enum VarRef {
    Local(usize),
    Up(usize),
    Global,
}

pub struct Compiler {
    fss: Vec<Fs>,
    chunk: String,
}

pub fn compile(src: &str, chunk: &str) -> R<Rc<Proto>> {
    let def = parse(src, chunk)?;
    let mut c = Compiler {
        fss: vec![],
        chunk: chunk.to_string(),
    };
    Ok(c.function(&def)?.0)
}

fn is_multi(e: &Expr) -> bool {
    matches!(e, Expr::Call { .. } | Expr::Method { .. })
}

fn collect_concat<'a>(e: &'a Expr, out: &mut Vec<&'a Expr>) {
    if let Expr::Bin(BinOp::Concat, l, r, _) = e {
        out.push(l);
        collect_concat(r, out);
    } else {
        out.push(e);
    }
}

impl Compiler {
    fn fs(&mut self) -> &mut Fs {
        self.fss.last_mut().unwrap()
    }

    fn err(&self, msg: &str) -> String {
        let line = self.fss.last().map(|f| f.line).unwrap_or(0);
        format!(
            "{}:{}: {}",
            crate::state::chunk_name_id(&self.chunk),
            line,
            msg
        )
    }

    fn emit(&mut self, i: u32) -> usize {
        let fs = self.fs();
        fs.code.push(i);
        let l = fs.line;
        fs.lines.push(l);
        fs.code.len() - 1
    }

    fn here(&mut self) -> usize {
        self.fs().code.len()
    }

    fn jmp(&mut self) -> usize {
        self.emit(asbx(JMP, 0, 0))
    }

    fn patch(&mut self, jumps: &[usize], target: usize) {
        for &j in jumps {
            let fs = self.fs();
            fs.code[j] = set_sbx(fs.code[j], target as i32 - (j as i32 + 1));
        }
    }

    fn patch_here(&mut self, jumps: &[usize]) {
        let h = self.here();
        self.patch(jumps, h);
    }

    fn reserve(&mut self, n: usize) -> R<usize> {
        let fs = self.fs();
        let r = fs.free;
        fs.free += n;
        if fs.free > fs.max {
            fs.max = fs.free;
        }
        if fs.free > 245 {
            return Err(self.err("function or expression too complex"));
        }
        Ok(r)
    }

    fn add_k(&mut self, v: Value) -> usize {
        let key = match &v {
            Value::Nil => KKey::Nil,
            Value::Num(n) => KKey::Num(n.to_bits()),
            Value::Str(s) => KKey::Str(s.to_vec()),
            _ => unreachable!(),
        };
        let fs = self.fs();
        if let Some(&i) = fs.kmap.get(&key) {
            return i;
        }
        fs.k.push(v);
        fs.kmap.insert(key, fs.k.len() - 1);
        fs.k.len() - 1
    }

    // ----- scopes ---------------------------------------------------------------------

    fn open_block(&mut self, is_loop: bool) {
        let fs = self.fs();
        let b = BlockInfo {
            is_loop,
            has_upval: false,
            breaks: vec![],
            start_free: fs.free,
            nvars: fs.vars.len(),
        };
        fs.blocks.push(b);
    }

    /// Leave a block; returns its `break` jumps. Emits the upvalue close when something captured a local.
    fn close_block(&mut self, emit_close: bool) -> Vec<usize> {
        let fs = self.fs();
        let b = fs.blocks.pop().unwrap();
        fs.vars.truncate(b.nvars);
        fs.free = b.start_free;
        if b.has_upval && emit_close {
            self.emit(abc(CLOSE, b.start_free, 0, 0));
        }
        b.breaks
    }

    fn declare(&mut self, name: &str, reg: usize) {
        let fs = self.fs();
        let block = fs.blocks.len() - 1;
        fs.vars.push(LocalVar {
            name: name.to_string(),
            reg,
            block,
        });
    }

    fn resolve(&mut self, name: &str) -> VarRef {
        let l = self.fss.len() - 1;
        self.resolve_at(l, name)
    }

    fn resolve_at(&mut self, level: usize, name: &str) -> VarRef {
        if let Some(v) = self.fss[level].vars.iter().rev().find(|v| v.name == name) {
            return VarRef::Local(v.reg);
        }
        if let Some(i) = self.fss[level].ups.iter().position(|u| u.name == name) {
            return VarRef::Up(i);
        }
        if level == 0 {
            return VarRef::Global;
        }
        match self.resolve_at(level - 1, name) {
            VarRef::Global => VarRef::Global,
            VarRef::Local(reg) => {
                let outer = &mut self.fss[level - 1];
                if let Some(v) = outer
                    .vars
                    .iter()
                    .rev()
                    .find(|v| v.name == name && v.reg == reg)
                {
                    let b = v.block;
                    outer.blocks[b].has_upval = true;
                }
                let ups = &mut self.fss[level].ups;
                ups.push(UpDesc {
                    name: name.to_string(),
                    from_local: true,
                    idx: reg,
                });
                VarRef::Up(ups.len() - 1)
            }
            VarRef::Up(i) => {
                let ups = &mut self.fss[level].ups;
                ups.push(UpDesc {
                    name: name.to_string(),
                    from_local: false,
                    idx: i,
                });
                VarRef::Up(ups.len() - 1)
            }
        }
    }

    // ----- functions ------------------------------------------------------------------

    fn function(&mut self, f: &FuncDef) -> R<(Rc<Proto>, Vec<UpDesc>)> {
        self.fss.push(Fs {
            code: vec![],
            lines: vec![],
            k: vec![],
            kmap: HashMap::new(),
            protos: vec![],
            vars: vec![],
            blocks: vec![],
            free: 0,
            max: 2,
            ups: vec![],
            line: f.line,
        });
        self.open_block(false);
        for p in &f.params {
            let r = self.reserve(1)?;
            self.declare(p, r);
        }
        if f.vararg {
            let r = self.reserve(1)?;
            self.declare("arg", r);
        }
        self.stmts(&f.body)?;
        self.fs().line = f.end_line;
        self.emit(abc(RETURN, 0, 1, 0));
        let fs = self.fss.pop().unwrap();
        let proto = Proto {
            source: self.chunk.clone(),
            line_defined: f.line,
            nups: fs.ups.len() as u8,
            num_params: f.params.len() as u8,
            is_vararg: if f.vararg { 3 } else { 0 },
            max_stack: (fs.max + 2).min(255) as u8,
            code: fs.code,
            k: fs.k,
            p: fs.protos,
            lines: fs.lines,
        };
        Ok((Rc::new(proto), fs.ups))
    }

    fn closure(&mut self, f: &FuncDef, dst: usize) -> R<()> {
        let (proto, ups) = self.function(f)?;
        let fs = self.fs();
        fs.protos.push(proto);
        let idx = fs.protos.len() - 1;
        self.emit(abx(CLOSURE, dst, idx));
        for u in ups {
            self.emit(if u.from_local {
                abc(MOVE, 0, u.idx, 0)
            } else {
                abc(GETUPVAL, 0, u.idx, 0)
            });
        }
        Ok(())
    }

    // ----- statements -----------------------------------------------------------------

    fn stmts(&mut self, body: &[Stmt]) -> R<()> {
        for s in body {
            self.stmt(s)?;
            // temporaries never outlive a statement
            let fs = self.fs();
            fs.free = fs.vars.last().map(|v| v.reg + 1).unwrap_or(0);
        }
        Ok(())
    }

    fn scoped(&mut self, body: &[Stmt]) -> R<()> {
        self.open_block(false);
        self.stmts(body)?;
        self.close_block(true);
        Ok(())
    }

    fn stmt(&mut self, s: &Stmt) -> R<()> {
        self.fs().line = s.line;
        match &s.kind {
            StmtKind::Local(names, exprs) => {
                let start = self.fs().free;
                self.explist(exprs, names.len())?;
                for (i, n) in names.iter().enumerate() {
                    self.declare(n, start + i);
                }
            }
            StmtKind::LocalFunction(name, f) => {
                let r = self.reserve(1)?;
                self.declare(name, r);
                self.closure(f, r)?;
            }
            StmtKind::Assign(targets, exprs) => self.assign(targets, exprs)?,
            StmtKind::Call(e) => {
                let save = self.fs().free;
                self.call(e, 0)?;
                self.fs().free = save;
            }
            StmtKind::Do(b) => self.scoped(b)?,
            StmtKind::While(cond, body) => {
                let start = self.here();
                let exits = self.cond_jump(cond, false)?;
                self.open_block(true);
                self.stmts(body)?;
                let breaks = self.close_block(true);
                let j = self.here();
                self.emit(asbx(JMP, 0, start as i32 - (j as i32 + 1)));
                self.patch_here(&exits);
                self.patch_here(&breaks);
            }
            StmtKind::Repeat(body, cond) => {
                let start = self.here();
                self.open_block(true);
                self.stmts(body)?;
                let again = self.cond_jump(cond, false)?;
                let has_up = self.fs().blocks.last().unwrap().has_upval;
                let close_at = self.fs().blocks.last().unwrap().start_free;
                if has_up {
                    self.emit(abc(CLOSE, close_at, 0, 0));
                    let exit = self.jmp();
                    self.patch_here(&again);
                    self.emit(abc(CLOSE, close_at, 0, 0));
                    let j = self.here();
                    self.emit(asbx(JMP, 0, start as i32 - (j as i32 + 1)));
                    self.patch_here(&[exit]);
                } else {
                    self.patch(&again, start);
                }
                let breaks = self.close_block(false);
                self.patch_here(&breaks);
            }
            StmtKind::If(arms, els) => {
                let mut ends = Vec::new();
                for (i, (cond, body)) in arms.iter().enumerate() {
                    let skip = self.cond_jump(cond, false)?;
                    self.scoped(body)?;
                    if i + 1 < arms.len() || els.is_some() {
                        ends.push(self.jmp());
                    }
                    self.patch_here(&skip);
                }
                if let Some(b) = els {
                    self.scoped(b)?;
                }
                self.patch_here(&ends);
            }
            StmtKind::NumFor {
                var,
                start,
                limit,
                step,
                body,
            } => {
                self.open_block(false);
                let base = self.fs().free;
                self.exp2next(start)?;
                self.exp2next(limit)?;
                match step {
                    Some(e) => {
                        self.exp2next(e)?;
                    }
                    None => {
                        let r = self.reserve(1)?;
                        let k = self.add_k(Value::Num(1.0));
                        self.emit(abx(LOADK, r, k));
                    }
                }
                for n in ["(for index)", "(for limit)", "(for step)"]
                    .iter()
                    .enumerate()
                {
                    self.declare(n.1, base + n.0);
                }
                self.emit(abc(SUB, base, base, base + 2));
                let prep = self.jmp();
                self.open_block(true);
                let v = self.reserve(1)?;
                self.declare(var, v);
                let body_start = self.here();
                self.stmts(body)?;
                let breaks = self.close_block(true);
                self.patch_here(&[prep]);
                let fl = self.here();
                self.emit(asbx(FORLOOP, base, body_start as i32 - (fl as i32 + 1)));
                self.patch_here(&breaks);
                self.close_block(false);
            }
            StmtKind::GenFor { names, exprs, body } => {
                self.open_block(false);
                let base = self.fs().free;
                self.explist(exprs, 2 + names.len())?;
                self.declare("(for generator)", base);
                self.declare("(for state)", base + 1);
                let prep = self.emit(asbx(TFORPREP, base, 0));
                self.open_block(true);
                for (i, n) in names.iter().enumerate() {
                    self.declare(n, base + 2 + i);
                }
                let body_start = self.here();
                self.stmts(body)?;
                let breaks = self.close_block(true);
                let tf = self.here();
                self.fs().code[prep] = set_sbx(self.fs().code[prep], tf as i32 - (prep as i32 + 1));
                self.emit(abc(TFORLOOP, base, 0, names.len() - 1));
                let j = self.here();
                self.emit(asbx(JMP, 0, body_start as i32 - (j as i32 + 1)));
                self.patch_here(&breaks);
                self.close_block(false);
            }
            StmtKind::Return(exprs) => self.ret(exprs)?,
            StmtKind::Break => {
                let fs = self.fs();
                let Some(bi) = fs.blocks.iter().rposition(|b| b.is_loop) else {
                    return Err(self.err("no loop to break"));
                };
                let close_at = fs.blocks[bi].start_free;
                self.emit(abc(CLOSE, close_at, 0, 0));
                let j = self.jmp();
                self.fs().blocks[bi].breaks.push(j);
            }
        }
        Ok(())
    }

    fn ret(&mut self, exprs: &[Expr]) -> R<()> {
        let save = self.fs().free;
        match exprs {
            [] => {
                self.emit(abc(RETURN, 0, 1, 0));
            }
            [e] if is_multi(e) => {
                let base = self.call(e, -1)?;
                // turn the call into a tail call
                let fs = self.fs();
                let last = fs.code.len() - 1;
                if op(fs.code[last]) == CALL {
                    fs.code[last] = (fs.code[last] & !0x3f) | TAILCALL;
                }
                self.emit(abc(RETURN, base, 0, 0));
            }
            [e] => {
                let r = self.exp2any(e)?;
                self.emit(abc(RETURN, r, 2, 0));
            }
            many => {
                let first = self.fs().free;
                let mut open = false;
                for (i, e) in many.iter().enumerate() {
                    if i == many.len() - 1 && is_multi(e) {
                        self.call(e, -1)?;
                        open = true;
                    } else {
                        self.exp2next(e)?;
                    }
                }
                self.emit(abc(RETURN, first, if open { 0 } else { many.len() + 1 }, 0));
            }
        }
        self.fs().free = save;
        Ok(())
    }

    /// Evaluate `exprs` into consecutive new registers, adjusted to exactly `want` values.
    fn explist(&mut self, exprs: &[Expr], want: usize) -> R<()> {
        let start = self.fs().free;
        let n = exprs.len();
        let mut open_filled = false;
        for (i, e) in exprs.iter().enumerate() {
            if i == n - 1 && is_multi(e) && want > i {
                self.call(e, (want - i) as i32)?;
                open_filled = true;
            } else {
                self.exp2next(e)?;
            }
        }
        if !open_filled && n < want {
            let first = self.reserve(want - n)?;
            self.emit(abc(LOADNIL, first, first + want - n - 1, 0));
        }
        let fs = self.fs();
        fs.free = start + want;
        if fs.free > fs.max {
            fs.max = fs.free;
        }
        Ok(())
    }

    fn assign(&mut self, targets: &[Expr], exprs: &[Expr]) -> R<()> {
        let save = self.fs().free;
        if targets.len() == 1 && exprs.len() == 1 {
            let e = &exprs[0];
            match &targets[0] {
                Expr::Name(n) => match self.resolve(n) {
                    VarRef::Local(r) => {
                        if matches!(e, Expr::Bin(BinOp::And | BinOp::Or, ..) | Expr::Table(_)) {
                            let t = self.exp2next(e)?;
                            self.emit(abc(MOVE, r, t, 0));
                        } else {
                            self.exp2reg(e, r)?;
                        }
                    }
                    VarRef::Up(i) => {
                        let r = self.exp2any(e)?;
                        self.emit(abc(SETUPVAL, r, i, 0));
                    }
                    VarRef::Global => {
                        let r = self.exp2any(e)?;
                        let k = self.add_k(Value::str(n));
                        self.emit(abx(SETGLOBAL, r, k));
                    }
                },
                Expr::Index(t, k) => {
                    let tr = self.exp2any(t)?;
                    let kk = self.exp2rk(k)?;
                    let v = self.exp2rk(e)?;
                    self.emit(abc(SETTABLE, tr, kk, v));
                }
                _ => return Err(self.err("cannot assign")),
            }
            self.fs().free = save;
            return Ok(());
        }
        enum T {
            Local(usize),
            Up(usize),
            Global(usize),
            Index(usize, usize),
        }
        let mut ts = Vec::new();
        for t in targets {
            ts.push(match t {
                Expr::Name(n) => match self.resolve(n) {
                    VarRef::Local(r) => T::Local(r),
                    VarRef::Up(i) => T::Up(i),
                    VarRef::Global => T::Global(self.add_k(Value::str(n))),
                },
                Expr::Index(t, k) => {
                    let tr = self.exp2any(t)?;
                    let kk = self.exp2rk(k)?;
                    T::Index(tr, kk)
                }
                _ => return Err(self.err("cannot assign")),
            });
        }
        let base = self.fs().free;
        self.explist(exprs, targets.len())?;
        for (i, t) in ts.iter().enumerate().rev() {
            let v = base + i;
            match *t {
                T::Local(r) => self.emit(abc(MOVE, r, v, 0)),
                T::Up(u) => self.emit(abc(SETUPVAL, v, u, 0)),
                T::Global(k) => self.emit(abx(SETGLOBAL, v, k)),
                T::Index(tr, kk) => self.emit(abc(SETTABLE, tr, kk, v)),
            };
        }
        self.fs().free = save;
        Ok(())
    }

    // ----- expressions ----------------------------------------------------------------

    fn exp2next(&mut self, e: &Expr) -> R<usize> {
        match e {
            Expr::Call { .. } | Expr::Method { .. } => self.call(e, 1),
            Expr::Table(fields) => self.table(fields),
            _ => {
                let r = self.reserve(1)?;
                self.exp2reg(e, r)?;
                Ok(r)
            }
        }
    }

    fn exp2any(&mut self, e: &Expr) -> R<usize> {
        if let Expr::Name(n) = e
            && let VarRef::Local(r) = self.resolve(n)
        {
            return Ok(r);
        }
        self.exp2next(e)
    }

    fn exp2rk(&mut self, e: &Expr) -> R<usize> {
        let k = match e {
            Expr::Num(n) => Some(Value::Num(*n as f32)),
            Expr::Str(s) => Some(Value::bytes(s)),
            Expr::Nil => Some(Value::Nil),
            _ => None,
        };
        if let Some(v) = k {
            let idx = self.add_k(v);
            if MAXSTACK as usize + idx <= MAXARG_C as usize {
                return Ok(MAXSTACK as usize + idx);
            }
        }
        self.exp2any(e)
    }

    fn exp2reg(&mut self, e: &Expr, dst: usize) -> R<()> {
        match e {
            Expr::Nil => {
                self.emit(abc(LOADNIL, dst, dst, 0));
            }
            Expr::True => {
                self.emit(abc(LOADBOOL, dst, 1, 0));
            }
            Expr::False => {
                self.emit(abc(LOADBOOL, dst, 0, 0));
            }
            Expr::Num(n) => {
                let k = self.add_k(Value::Num(*n as f32));
                self.emit(abx(LOADK, dst, k));
            }
            Expr::Str(s) => {
                let k = self.add_k(Value::bytes(s));
                self.emit(abx(LOADK, dst, k));
            }
            Expr::Name(n) => match self.resolve(n) {
                VarRef::Local(r) => {
                    if r != dst {
                        self.emit(abc(MOVE, dst, r, 0));
                    }
                }
                VarRef::Up(i) => {
                    self.emit(abc(GETUPVAL, dst, i, 0));
                }
                VarRef::Global => {
                    let k = self.add_k(Value::str(n));
                    self.emit(abx(GETGLOBAL, dst, k));
                }
            },
            Expr::Index(t, k) => {
                let save = self.fs().free;
                let tr = self.exp2any(t)?;
                let kk = self.exp2rk(k)?;
                self.emit(abc(GETTABLE, dst, tr, kk));
                self.fs().free = save;
            }
            Expr::Call { .. } | Expr::Method { .. } => {
                let save = self.fs().free;
                let base = self.call(e, 1)?;
                if base != dst {
                    self.emit(abc(MOVE, dst, base, 0));
                }
                self.fs().free = save;
            }
            Expr::Func(f) => self.closure(f, dst)?,
            Expr::Paren(x) => self.exp2reg(x, dst)?,
            Expr::Neg(x, line) => {
                let save = self.fs().free;
                let r = self.exp2any(x)?;
                self.fs().line = *line;
                self.emit(abc(UNM, dst, r, 0));
                self.fs().free = save;
            }
            Expr::Not(x) => {
                let save = self.fs().free;
                let r = self.exp2any(x)?;
                self.emit(abc(NOT, dst, r, 0));
                self.fs().free = save;
            }
            Expr::Table(fields) => {
                let save = self.fs().free;
                let t = self.table(fields)?;
                self.emit(abc(MOVE, dst, t, 0));
                self.fs().free = save;
            }
            Expr::Bin(op, l, r, line) => match op {
                BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Pow => {
                    let save = self.fs().free;
                    let b = self.exp2rk(l)?;
                    let c = self.exp2rk(r)?;
                    self.fs().free = save;
                    self.fs().line = *line;
                    let o = match op {
                        BinOp::Add => ADD,
                        BinOp::Sub => SUB,
                        BinOp::Mul => MUL,
                        BinOp::Div => DIV,
                        _ => POW,
                    };
                    self.emit(abc(o, dst, b, c));
                }
                BinOp::Concat => {
                    let save = self.fs().free;
                    let mut parts = Vec::new();
                    collect_concat(e, &mut parts);
                    let first = self.fs().free;
                    for p in &parts {
                        self.exp2next(p)?;
                    }
                    let last = self.fs().free - 1;
                    self.fs().line = *line;
                    self.emit(abc(CONCAT, dst, first, last));
                    self.fs().free = save;
                }
                BinOp::And | BinOp::Or => {
                    self.exp2reg(l, dst)?;
                    self.emit(abc(TEST, dst, dst, usize::from(*op == BinOp::Or)));
                    let j = self.jmp();
                    self.exp2reg(r, dst)?;
                    self.patch_here(&[j]);
                }
                _ => {
                    let jumps = self.cond_jump(e, true)?;
                    self.emit(abc(LOADBOOL, dst, 0, 1));
                    self.patch_here(&jumps);
                    self.emit(abc(LOADBOOL, dst, 1, 0));
                }
            },
        }
        Ok(())
    }

    /// Jumps taken when the truth of `e` equals `when`; falls through otherwise.
    fn cond_jump(&mut self, e: &Expr, when: bool) -> R<Vec<usize>> {
        match e {
            Expr::Not(x) => self.cond_jump(x, !when),
            Expr::Paren(x) if !is_multi(x) => self.cond_jump(x, when),
            Expr::Bin(BinOp::And, l, r, _) => {
                if !when {
                    let mut j = self.cond_jump(l, false)?;
                    j.extend(self.cond_jump(r, false)?);
                    Ok(j)
                } else {
                    let skip = self.cond_jump(l, false)?;
                    let j = self.cond_jump(r, true)?;
                    self.patch_here(&skip);
                    Ok(j)
                }
            }
            Expr::Bin(BinOp::Or, l, r, _) => {
                if when {
                    let mut j = self.cond_jump(l, true)?;
                    j.extend(self.cond_jump(r, true)?);
                    Ok(j)
                } else {
                    let skip = self.cond_jump(l, true)?;
                    let j = self.cond_jump(r, false)?;
                    self.patch_here(&skip);
                    Ok(j)
                }
            }
            Expr::Bin(
                op @ (BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge),
                l,
                r,
                line,
            ) => {
                let save = self.fs().free;
                let lb = self.exp2rk(l)?;
                let rb = self.exp2rk(r)?;
                self.fs().free = save;
                self.fs().line = *line;
                let (o, a, b, c) = match op {
                    BinOp::Eq => (EQ, when, lb, rb),
                    BinOp::Ne => (EQ, !when, lb, rb),
                    BinOp::Lt => (LT, when, lb, rb),
                    BinOp::Le => (LE, when, lb, rb),
                    BinOp::Gt => (LT, when, rb, lb),
                    _ => (LE, when, rb, lb),
                };
                self.emit(abc(o, usize::from(a), b, c));
                Ok(vec![self.jmp()])
            }
            Expr::True | Expr::Num(_) | Expr::Str(_) | Expr::Table(_) | Expr::Func(_) => {
                Ok(if when { vec![self.jmp()] } else { vec![] })
            }
            Expr::Nil | Expr::False => Ok(if !when { vec![self.jmp()] } else { vec![] }),
            _ => {
                let save = self.fs().free;
                let r = self.exp2any(e)?;
                self.fs().free = save;
                self.emit(abc(TEST, r, r, usize::from(when)));
                Ok(vec![self.jmp()])
            }
        }
    }

    /// Compile a call; returns the base register. `nres` of -1 leaves the results open.
    fn call(&mut self, e: &Expr, nres: i32) -> R<usize> {
        let base = self.fs().free;
        let (args, line, extra) = match e {
            Expr::Call { f, args, line } => {
                self.exp2next(f)?;
                (args, *line, 0)
            }
            Expr::Method {
                obj,
                name,
                args,
                line,
            } => {
                let o = self.exp2any(obj)?;
                self.fs().free = base;
                self.reserve(2)?;
                let k = self.add_k(Value::bytes(name));
                if MAXSTACK as usize + k > MAXARG_C as usize {
                    return Err(self.err("too many constants"));
                }
                self.emit(abc(SELF, base, o, MAXSTACK as usize + k));
                (args, *line, 1)
            }
            _ => unreachable!(),
        };
        let mut open = false;
        for (i, a) in args.iter().enumerate() {
            if i == args.len() - 1 && is_multi(a) {
                self.call(a, -1)?;
                open = true;
            } else {
                self.exp2next(a)?;
            }
        }
        self.fs().line = line;
        let b = if open { 0 } else { args.len() + extra + 1 };
        self.emit(abc(CALL, base, b, (nres + 1) as usize));
        let fs = self.fs();
        fs.free = base + nres.max(0) as usize;
        if fs.free > fs.max {
            fs.max = fs.free;
        }
        Ok(base)
    }

    fn table(&mut self, fields: &[Field]) -> R<usize> {
        let t = self.reserve(1)?;
        let npos = fields.iter().filter(|f| matches!(f, Field::Pos(_))).count();
        let nhash = fields.len() - npos;
        let log = if nhash == 0 {
            0
        } else {
            (usize::BITS - nhash.leading_zeros()) as usize
        };
        self.emit(abc(NEWTABLE, t, npos.min(MAXARG_C as usize), log.min(8)));
        let mut pending = 0usize;
        let mut total = 0usize;
        let fpf = FPF as usize;
        for (idx, f) in fields.iter().enumerate() {
            match f {
                Field::Pos(e) => {
                    if idx == fields.len() - 1 && is_multi(e) {
                        self.call(e, -1)?;
                        self.emit(abx(SETLISTO, t, total));
                        pending = 0;
                        self.fs().free = t + 1;
                        continue;
                    }
                    self.exp2next(e)?;
                    pending += 1;
                    if pending == fpf {
                        self.emit(abx(SETLIST, t, total + pending - 1));
                        total += pending;
                        pending = 0;
                        self.fs().free = t + 1;
                    }
                }
                Field::Named(k, v) => {
                    let save = self.fs().free;
                    let kk = self.exp2rk(k)?;
                    let vv = self.exp2rk(v)?;
                    self.emit(abc(SETTABLE, t, kk, vv));
                    self.fs().free = save;
                }
            }
        }
        if pending > 0 {
            self.emit(abx(SETLIST, t, total + pending - 1));
        }
        self.fs().free = t + 1;
        Ok(t)
    }
}

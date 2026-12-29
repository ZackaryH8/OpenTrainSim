//! Compiling functions and statements: blocks, assignment, return and lists of expressions.

use super::*;

impl Compiler {
    pub(super) fn function(&mut self, f: &FuncDef) -> R<(Rc<Proto>, Vec<UpDesc>)> {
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
            locvars: vec![],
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
        self.end_locals(0);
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
            locvars: fs.locvars,
        };
        Ok((Rc::new(proto), fs.ups))
    }

    pub(super) fn closure(&mut self, f: &FuncDef, dst: usize) -> R<()> {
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

    pub(super) fn stmts(&mut self, body: &[Stmt]) -> R<()> {
        for s in body {
            self.stmt(s)?;
            // temporaries never outlive a statement
            let fs = self.fs();
            fs.free = fs.vars.last().map(|v| v.reg + 1).unwrap_or(0);
        }
        Ok(())
    }

    pub(super) fn scoped(&mut self, body: &[Stmt]) -> R<()> {
        self.open_block(false);
        self.stmts(body)?;
        self.close_block(true);
        Ok(())
    }

    pub(super) fn stmt(&mut self, s: &Stmt) -> R<()> {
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

    pub(super) fn ret(&mut self, exprs: &[Expr]) -> R<()> {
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
    pub(super) fn explist(&mut self, exprs: &[Expr], want: usize) -> R<()> {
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

    pub(super) fn assign(&mut self, targets: &[Expr], exprs: &[Expr]) -> R<()> {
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
}

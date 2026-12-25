//! Compiling expressions into registers and constants, conditional jumps, calls and table constructors.

use super::*;

impl Compiler {
    pub(super) fn exp2next(&mut self, e: &Expr) -> R<usize> {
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

    pub(super) fn exp2any(&mut self, e: &Expr) -> R<usize> {
        if let Expr::Name(n) = e
            && let VarRef::Local(r) = self.resolve(n)
        {
            return Ok(r);
        }
        self.exp2next(e)
    }

    pub(super) fn exp2rk(&mut self, e: &Expr) -> R<usize> {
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

    pub(super) fn exp2reg(&mut self, e: &Expr, dst: usize) -> R<()> {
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
    pub(super) fn cond_jump(&mut self, e: &Expr, when: bool) -> R<Vec<usize>> {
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
    pub(super) fn call(&mut self, e: &Expr, nres: i32) -> R<usize> {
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

    pub(super) fn table(&mut self, fields: &[Field]) -> R<usize> {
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

//! Emitting instructions, patching jumps, and the blocks, locals and upvalues of a function being compiled.

use super::*;

impl Compiler {
    pub(super) fn fs(&mut self) -> &mut Fs {
        self.fss.last_mut().unwrap()
    }

    pub(super) fn err(&self, msg: &str) -> String {
        let line = self.fss.last().map(|f| f.line).unwrap_or(0);
        format!(
            "{}:{}: {}",
            crate::state::chunk_name_id(&self.chunk),
            line,
            msg
        )
    }

    pub(super) fn emit(&mut self, i: u32) -> usize {
        let fs = self.fs();
        fs.code.push(i);
        let l = fs.line;
        fs.lines.push(l);
        fs.code.len() - 1
    }

    pub(super) fn here(&mut self) -> usize {
        self.fs().code.len()
    }

    pub(super) fn jmp(&mut self) -> usize {
        self.emit(asbx(JMP, 0, 0))
    }

    pub(super) fn patch(&mut self, jumps: &[usize], target: usize) {
        for &j in jumps {
            let fs = self.fs();
            fs.code[j] = set_sbx(fs.code[j], target as i32 - (j as i32 + 1));
        }
    }

    pub(super) fn patch_here(&mut self, jumps: &[usize]) {
        let h = self.here();
        self.patch(jumps, h);
    }

    pub(super) fn reserve(&mut self, n: usize) -> R<usize> {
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

    pub(super) fn add_k(&mut self, v: Value) -> usize {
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

    pub(super) fn open_block(&mut self, is_loop: bool) {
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
    pub(super) fn close_block(&mut self, emit_close: bool) -> Vec<usize> {
        let nvars = self.fs().blocks.last().unwrap().nvars;
        self.end_locals(nvars);
        let fs = self.fs();
        let b = fs.blocks.pop().unwrap();
        fs.vars.truncate(b.nvars);
        fs.free = b.start_free;
        if b.has_upval && emit_close {
            self.emit(abc(CLOSE, b.start_free, 0, 0));
        }
        b.breaks
    }

    /// Ends the scope of the locals declared from index `from` on, at the current pc.
    pub(super) fn end_locals(&mut self, from: usize) {
        let fs = self.fs();
        let end = fs.code.len();
        for v in &fs.vars[from..] {
            fs.locvars[v.info].end = end;
        }
    }

    pub(super) fn declare(&mut self, name: &str, reg: usize) {
        let fs = self.fs();
        let block = fs.blocks.len() - 1;
        let info = fs.locvars.len();
        fs.locvars.push(LocVar {
            name: name.to_string(),
            reg,
            start: fs.code.len(),
            end: 0,
        });
        fs.vars.push(LocalVar {
            name: name.to_string(),
            reg,
            block,
            info,
        });
    }

    pub(super) fn resolve(&mut self, name: &str) -> VarRef {
        let l = self.fss.len() - 1;
        self.resolve_at(l, name)
    }

    pub(super) fn resolve_at(&mut self, level: usize, name: &str) -> VarRef {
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
}

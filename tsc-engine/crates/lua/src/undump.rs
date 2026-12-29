//! Loader for compiled chunks (`luac` output, Lua 5.0 format).
//!
//! Accepts the sizes the game's scripts use (4-byte int, size_t and instruction, 8-byte numbers),
//! little endian, and a 64-bit host. Numbers are narrowed to single precision as the game does.

use std::rc::Rc;

use crate::value::{LocVar, Proto, Value};

pub const SIGNATURE: &[u8] = b"\x1bLua";

struct R<'a> {
    d: &'a [u8],
    p: usize,
    int: usize,
    size_t: usize,
    num: usize,
}

impl R<'_> {
    fn take(&mut self, n: usize) -> Result<&[u8], String> {
        if self.p + n > self.d.len() {
            return Err("truncated precompiled chunk".into());
        }
        let s = &self.d[self.p..self.p + n];
        self.p += n;
        Ok(s)
    }

    fn uint(&mut self, size: usize) -> Result<u64, String> {
        let b = self.take(size)?;
        Ok(b.iter().rev().fold(0u64, |a, x| (a << 8) | u64::from(*x)))
    }

    fn int(&mut self) -> Result<usize, String> {
        let n = self.int;
        let v = self.uint(n)?;
        // a count can never exceed what is left to read
        if v as usize > self.d.len() * 8 + 16 {
            return Err("bad count in precompiled chunk".into());
        }
        Ok(v as usize)
    }

    fn byte(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }

    fn string(&mut self) -> Result<Option<Vec<u8>>, String> {
        let n = self.size_t;
        let len = self.uint(n)? as usize;
        if len == 0 {
            return Ok(None);
        }
        let b = self.take(len)?;
        Ok(Some(b[..len - 1].to_vec()))
    }

    fn number(&mut self) -> Result<f32, String> {
        let n = self.num;
        let b = self.take(n)?;
        match n {
            8 => Ok(f64::from_le_bytes(b.try_into().unwrap()) as f32),
            4 => Ok(f32::from_le_bytes(b.try_into().unwrap())),
            _ => Err("unsupported number size".into()),
        }
    }
}

pub fn is_compiled(d: &[u8]) -> bool {
    d.starts_with(SIGNATURE)
}

pub fn undump(d: &[u8], name: &str) -> Result<Rc<Proto>, String> {
    if !is_compiled(d) {
        return Err("not a precompiled chunk".into());
    }
    if d.len() < 22 {
        return Err("truncated precompiled chunk".into());
    }
    if d[4] != 0x50 {
        return Err(format!(
            "{name}: bad version in precompiled chunk (0x{:02x})",
            d[4]
        ));
    }
    if d[5] != 1 {
        return Err("big endian chunks are not supported".into());
    }
    let (int, size_t, instr) = (d[6] as usize, d[7] as usize, d[8] as usize);
    if instr != 4 || d[9] != 6 || d[10] != 8 || d[11] != 9 || d[12] != 9 {
        return Err("unsupported instruction layout".into());
    }
    let num = d[13] as usize;
    if !(1..=8).contains(&int) || !(1..=8).contains(&size_t) {
        return Err("unsupported integer sizes".into());
    }
    // the test number 3.14159265358979323846e7 checks the representation
    let mut r = R {
        d,
        p: 14,
        int,
        size_t,
        num,
    };
    let test = r.number()?;
    if (test - 31415926.0).abs() > 4.0 {
        return Err("unknown number representation in precompiled chunk".into());
    }
    function(&mut r, name)
}

fn function(r: &mut R, name: &str) -> Result<Rc<Proto>, String> {
    let source = r
        .string()?
        .map(|s| String::from_utf8_lossy(&s).into_owned())
        .unwrap_or_else(|| name.to_string());
    let line_defined = r.int()? as i32;
    let nups = r.byte()?;
    let num_params = r.byte()?;
    let is_vararg = r.byte()?;
    let max_stack = r.byte()?;
    // line info is kept, local variables are read for the names in errors
    let n = r.int()?;
    let mut lines = Vec::with_capacity(n);
    for _ in 0..n {
        lines.push(r.int()? as i32);
    }
    let nloc = r.int()?;
    let mut locvars: Vec<LocVar> = Vec::with_capacity(nloc);
    for _ in 0..nloc {
        let name = String::from_utf8_lossy(&r.string()?.unwrap_or_default()).into_owned();
        let start = r.int()?;
        let end = r.int()?;
        // a local's register is the number of earlier locals still active when it starts
        let reg = locvars
            .iter()
            .filter(|v| v.start <= start && start < v.end)
            .count();
        locvars.push(LocVar {
            name,
            reg,
            start,
            end,
        });
    }
    for _ in 0..r.int()? {
        r.string()?;
    }
    let nk = r.int()?;
    let mut k = Vec::with_capacity(nk);
    for _ in 0..nk {
        k.push(match r.byte()? {
            0 => Value::Nil,
            3 => Value::Num(r.number()?),
            4 => Value::bytes(&r.string()?.unwrap_or_default()),
            t => return Err(format!("bad constant type {t} in precompiled chunk")),
        });
    }
    let np = r.int()?;
    let mut p = Vec::with_capacity(np);
    for _ in 0..np {
        p.push(function(r, &source)?);
    }
    let ni = r.int()?;
    let mut code = Vec::with_capacity(ni);
    for _ in 0..ni {
        code.push(r.uint(4)? as u32);
    }
    Ok(Rc::new(Proto {
        source,
        line_defined,
        nups,
        num_params,
        is_vararg,
        max_stack,
        code,
        k,
        p,
        lines,
        locvars,
    }))
}

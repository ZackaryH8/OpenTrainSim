//! Reader/writer for the `.otst` v1 hook-log format (see traces/README.md).

use std::fmt;

pub const MAGIC: &[u8; 8] = b"OTSTRACE";
pub const VERSION: u16 = 1;
/// Header flag: arg0 of every record is a script tag.
pub const FLAG_SCRIPT_TAGS: u16 = 1;

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Nil,
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(String),
}

impl Value {
    pub fn type_name(&self) -> &'static str {
        match self {
            Value::Nil => "nil",
            Value::Bool(_) => "bool",
            Value::Int(_) => "int",
            Value::Float(_) => "float",
            Value::Str(_) => "string",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Call,
    Return,
}

#[derive(Debug, Clone)]
pub struct Record {
    pub t_us: u64,
    pub tid: u32,
    pub kind: Kind,
    pub name: String,
    pub args: Vec<Value>,
}

#[derive(Debug)]
pub enum ParseError {
    BadMagic,
    BadVersion(u16),
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ParseError::BadMagic => write!(f, "not an .otst file (bad magic)"),
            ParseError::BadVersion(v) => write!(f, "unsupported .otst version {v}"),
        }
    }
}

/// Result of parsing a whole file. Corruption is summarised, never echoed.
pub struct Parsed {
    /// Header flags bit 0: arg0 of every record is a script tag.
    pub tagged: bool,
    pub records: Vec<Record>,
    /// Index of the record at which parsing stopped early, if any.
    pub stopped_at: Option<usize>,
    /// Bytes left unparsed after stopping.
    pub trailing_bytes: usize,
}

struct Cursor<'a> {
    b: &'a [u8],
    p: usize,
}

impl<'a> Cursor<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let s = self.b.get(self.p..self.p.checked_add(n)?)?;
        self.p += n;
        Some(s)
    }
    fn u8(&mut self) -> Option<u8> {
        Some(self.take(1)?[0])
    }
    fn u16(&mut self) -> Option<u16> {
        Some(u16::from_le_bytes(self.take(2)?.try_into().ok()?))
    }
    fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }
    fn u64(&mut self) -> Option<u64> {
        Some(u64::from_le_bytes(self.take(8)?.try_into().ok()?))
    }
    fn str16(&mut self) -> Option<String> {
        let n = self.u16()? as usize;
        String::from_utf8(self.take(n)?.to_vec()).ok()
    }
    fn done(&self) -> bool {
        self.p == self.b.len()
    }
}

fn parse_value(c: &mut Cursor) -> Option<Value> {
    Some(match c.u8()? {
        0 => Value::Nil,
        1 => Value::Bool(c.u8()? != 0),
        2 => Value::Int(c.u64()? as i64),
        3 => Value::Float(f64::from_bits(c.u64()?)),
        4 => Value::Str(c.str16()?),
        _ => return None,
    })
}

fn parse_body(body: &[u8]) -> Option<Record> {
    let mut c = Cursor { b: body, p: 0 };
    let t_us = c.u64()?;
    let tid = c.u32()?;
    let kind = match c.u8()? {
        0 => Kind::Call,
        1 => Kind::Return,
        _ => return None,
    };
    let name = c.str16()?;
    let argc = c.u8()?;
    let mut args = Vec::with_capacity(argc as usize);
    for _ in 0..argc {
        args.push(parse_value(&mut c)?);
    }
    if !c.done() {
        return None;
    }
    Some(Record { t_us, tid, kind, name, args })
}

pub fn parse(bytes: &[u8]) -> Result<Parsed, ParseError> {
    if bytes.len() < 12 || &bytes[..8] != MAGIC {
        return Err(ParseError::BadMagic);
    }
    let ver = u16::from_le_bytes([bytes[8], bytes[9]]);
    if ver != VERSION {
        return Err(ParseError::BadVersion(ver));
    }
    let tagged = u16::from_le_bytes([bytes[10], bytes[11]]) & FLAG_SCRIPT_TAGS != 0;
    let mut c = Cursor { b: bytes, p: 12 };
    let mut records = Vec::new();
    let mut stopped_at = None;
    while !c.done() {
        let start = c.p;
        let rec = c
            .u32()
            .and_then(|len| c.take(len as usize))
            .and_then(parse_body);
        match rec {
            Some(r) => records.push(r),
            None => {
                stopped_at = Some(records.len());
                c.p = start;
                break;
            }
        }
    }
    let trailing_bytes = bytes.len() - c.p;
    Ok(Parsed { tagged, records, stopped_at, trailing_bytes })
}

// ---- writer (used by `tq demo` and tests) ----

pub fn header(flags: u16) -> Vec<u8> {
    let mut v = MAGIC.to_vec();
    v.extend_from_slice(&VERSION.to_le_bytes());
    v.extend_from_slice(&flags.to_le_bytes());
    v
}

fn put_str16(out: &mut Vec<u8>, s: &str) {
    out.extend_from_slice(&(s.len() as u16).to_le_bytes());
    out.extend_from_slice(s.as_bytes());
}

pub fn encode(r: &Record) -> Vec<u8> {
    let mut b = Vec::new();
    b.extend_from_slice(&r.t_us.to_le_bytes());
    b.extend_from_slice(&r.tid.to_le_bytes());
    b.push(match r.kind {
        Kind::Call => 0,
        Kind::Return => 1,
    });
    put_str16(&mut b, &r.name);
    b.push(r.args.len() as u8);
    for a in &r.args {
        match a {
            Value::Nil => b.push(0),
            Value::Bool(x) => b.extend_from_slice(&[1, *x as u8]),
            Value::Int(x) => {
                b.push(2);
                b.extend_from_slice(&x.to_le_bytes());
            }
            Value::Float(x) => {
                b.push(3);
                b.extend_from_slice(&x.to_bits().to_le_bytes());
            }
            Value::Str(s) => {
                b.push(4);
                put_str16(&mut b, s);
            }
        }
    }
    let mut out = (b.len() as u32).to_le_bytes().to_vec();
    out.extend(b);
    out
}

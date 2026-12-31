//! Loads the game's `GameManagerVC64.dll` without the game and runs steps on it.
//! One JSON request per line on stdin; one answer per line on stdout after a `\x01`,
//! which sets it apart from anything the game code prints.

use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::ffi::c_void;
use std::io::{BufRead, Write};

const IDA_BASE: u64 = 0x1_8000_0000;
const GAME: &str = "S:\\steamapps\\common\\RailWorks";

#[link(name = "kernel32", kind = "raw-dylib")]
unsafe extern "system" {
    fn LoadLibraryExA(name: *const u8, file: *mut c_void, flags: u32) -> u64;
    fn SetDllDirectoryA(name: *const u8) -> i32;
    fn GetLastError() -> u32;
    fn GetCurrentProcess() -> isize;
    fn ReadProcessMemory(p: isize, from: u64, to: *mut u8, n: usize, done: *mut usize) -> i32;
    fn WriteProcessMemory(p: isize, to: u64, from: *const u8, n: usize, done: *mut usize) -> i32;
    fn VirtualProtect(at: u64, n: usize, new: u32, old: *mut u32) -> i32;
    fn FlushInstructionCache(p: isize, at: u64, n: usize) -> i32;
    fn SetUnhandledExceptionFilter(f: unsafe extern "system" fn(*const Pointers) -> i32) -> *mut c_void;
    fn RtlCaptureStackBackTrace(skip: u32, count: u32, frames: *mut u64, hash: *mut u32) -> u16;
    fn ExitProcess(code: u32) -> !;
}

#[repr(C)]
struct Record {
    code: u32,
    flags: u32,
    next: *const Record,
    at: u64,
    count: u32,
    info: [u64; 15],
}
#[repr(C)]
struct Pointers {
    record: *const Record,
    context: *const c_void,
}

static mut BASE: u64 = 0;
static mut SIZE: u64 = 0;

/// An address in the loaded DLL as IDA shows it; others are left as they are.
fn to_ida(at: u64) -> String {
    let (base, size) = unsafe { (BASE, SIZE) };
    if at >= base && at < base + size {
        format!("{:#x}", at - base + IDA_BASE)
    } else {
        format!("{at:#x} (outside the DLL)")
    }
}

fn reply(v: Value) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "\x01{v}");
    let _ = out.flush();
}

unsafe extern "system" fn crashed(p: *const Pointers) -> i32 {
    unsafe {
        let r = &*(*p).record;
        let mut frames = [0u64; 40];
        let n = RtlCaptureStackBackTrace(0, 40, frames.as_mut_ptr(), std::ptr::null_mut());
        let (base, size) = (BASE, SIZE);
        let stack: Vec<String> = frames[..n as usize]
            .iter()
            .filter(|&&f| f >= base && f < base + size)
            .map(|&f| to_ida(f))
            .collect();
        let mut v = json!({ "code": format!("{:#x}", r.code), "at": to_ida(r.at), "stack": stack });
        if r.code == 0xc000_0005 {
            v["access"] = json!(format!("{} {:#x}", if r.info[0] == 1 { "write" } else { "read" }, r.info[1]));
        }
        reply(json!({ "crash": v }));
        ExitProcess(3)
    }
}

/// Calls with up to 16 arguments. The first four go in both the integer and the float
/// registers, so one trampoline serves every signature. Returns (rax, xmm0).
unsafe fn raw_call(f: u64, args: &[u64; 16]) -> (u64, u64) {
    let (rax, xmm0): (u64, u64);
    unsafe {
        std::arch::asm!(
            "sub rsp, 128",
            ".set i, 4",
            ".rept 12",
            "mov rax, [r10 + i*8]",
            "mov [rsp + i*8], rax",
            ".set i, i+1",
            ".endr",
            "mov rcx, [r10]",
            "mov rdx, [r10 + 8]",
            "mov r8, [r10 + 16]",
            "mov r9, [r10 + 24]",
            "movq xmm0, rcx",
            "movq xmm1, rdx",
            "movq xmm2, r8",
            "movq xmm3, r9",
            "call r11",
            "movq rdx, xmm0",
            "add rsp, 128",
            in("r10") args.as_ptr(),
            in("r11") f,
            lateout("rax") rax,
            lateout("rdx") xmm0,
            clobber_abi("win64"),
        );
    }
    (rax, xmm0)
}

fn peek(at: u64, n: usize) -> Result<Vec<u8>, String> {
    let mut buf = vec![0; n];
    let mut done = 0;
    let ok = unsafe { ReadProcessMemory(GetCurrentProcess(), at, buf.as_mut_ptr(), n, &mut done) };
    if ok == 0 || done != n { Err(format!("cannot read {n} bytes at {}", to_ida(at))) } else { Ok(buf) }
}

fn poke(at: u64, bytes: &[u8]) -> Result<(), String> {
    let mut done = 0;
    let ok = unsafe { WriteProcessMemory(GetCurrentProcess(), at, bytes.as_ptr(), bytes.len(), &mut done) };
    if ok == 0 || done != bytes.len() { Err(format!("cannot write at {}", to_ida(at))) } else { Ok(()) }
}

#[derive(Default)]
struct State {
    /// Named results of earlier steps.
    names: HashMap<String, u64>,
    /// Memory handed out, kept until the process ends. `u128` for 16-byte alignment.
    blocks: Vec<Box<[u128]>>,
    /// Stubbed functions and the bytes they had.
    stubs: HashMap<u64, Vec<u8>>,
}

impl State {
    fn block(&mut self, size: usize) -> u64 {
        let mut b = vec![0u128; size.div_ceil(16).max(1)].into_boxed_slice();
        let at = b.as_mut_ptr() as u64;
        self.blocks.push(b);
        at
    }

    /// `123`, `"0x180d0c300"` (IDA address or plain number), `"$name"`, `"$name+0x10"`.
    fn int(&self, v: &Value) -> Result<u64, String> {
        if let Some(n) = v.as_u64().or_else(|| v.as_i64().map(|n| n as u64)) {
            return Ok(self.rebase(n));
        }
        let s = v.as_str().ok_or_else(|| format!("not an address or integer: {v}"))?;
        let mut total = 0u64;
        for term in s.split('+').map(str::trim) {
            total = total.wrapping_add(if let Some(name) = term.strip_prefix('$') {
                *self.names.get(name).ok_or_else(|| format!("no name ${name}"))?
            } else {
                let n = match term.strip_prefix("0x") {
                    Some(hex) => u64::from_str_radix(hex, 16),
                    None => term.parse(),
                };
                self.rebase(n.map_err(|_| format!("bad number {term:?}"))?)
            });
        }
        Ok(total)
    }

    fn rebase(&self, n: u64) -> u64 {
        let (base, size) = unsafe { (BASE, SIZE) };
        if n >= IDA_BASE && n < IDA_BASE + size { n - IDA_BASE + base } else { n }
    }

    /// The bytes of one value of a type.
    fn encode(&mut self, ty: &str, v: &Value) -> Result<Vec<u8>, String> {
        let float = || v.as_f64().ok_or_else(|| format!("not a number: {v}"));
        let text = || v.as_str().ok_or_else(|| format!("not a string: {v}"));
        Ok(match ty {
            "f32" => (float()? as f32).to_le_bytes().to_vec(),
            "f64" => float()?.to_le_bytes().to_vec(),
            "u8" | "i8" => self.int(v)?.to_le_bytes()[..1].to_vec(),
            "u16" | "i16" => self.int(v)?.to_le_bytes()[..2].to_vec(),
            "u32" | "i32" => self.int(v)?.to_le_bytes()[..4].to_vec(),
            "u64" | "i64" | "ptr" => self.int(v)?.to_le_bytes().to_vec(),
            "cstr" => [text()?.as_bytes(), &[0]].concat(),
            "hex" => {
                let s: String = text()?.split_whitespace().collect();
                (0..s.len())
                    .step_by(2)
                    .map(|i| s.get(i..i + 2).and_then(|h| u8::from_str_radix(h, 16).ok()))
                    .collect::<Option<_>>()
                    .ok_or("bad hex")?
            }
            _ => return Err(format!("unknown type {ty:?}")),
        })
    }

    /// One argument as the 64 bits of its register or stack slot.
    fn arg(&mut self, v: &Value) -> Result<u64, String> {
        if let Some((ty, v)) = v.as_object().and_then(|o| o.iter().next()) {
            if ty == "cstr" {
                let bytes = self.encode("cstr", v)?;
                let at = self.block(bytes.len());
                poke(at, &bytes)?;
                return Ok(at);
            }
            let mut bytes = self.encode(ty, v)?;
            bytes.resize(8, 0);
            return Ok(u64::from_le_bytes(bytes[..8].try_into().unwrap()));
        }
        if v.is_f64() {
            return Err(format!("say which float: {{\"f32\": {v}}} or {{\"f64\": {v}}}"));
        }
        self.int(v)
    }

    fn step(&mut self, s: &Map<String, Value>) -> Result<Value, String> {
        let op = s.get("op").and_then(Value::as_str).ok_or("step without op")?;
        let field = |k: &str| s.get(k).ok_or_else(|| format!("{op} needs {k:?}"));
        let ty = s.get("type").and_then(Value::as_str);
        let name = s.get("as").and_then(Value::as_str);
        let (value, saved) = match op {
            "alloc" => {
                let at = self.block(self.int(field("size")?)? as usize);
                (json!(format!("{at:#x}")), Some(at))
            }
            "write" => {
                let at = self.int(field("at")?)?;
                let ty = ty.ok_or("write needs \"type\"")?;
                let v = field("value")?;
                let mut bytes = Vec::new();
                match v.as_array() {
                    Some(all) => {
                        for v in all {
                            bytes.extend(self.encode(ty, v)?);
                        }
                    }
                    None => bytes = self.encode(ty, v)?,
                }
                if !bytes.is_empty() {
                    poke(at, &bytes)?;
                }
                (Value::Null, None)
            }
            "read" => {
                let at = self.int(field("at")?)?;
                let ty = ty.ok_or("read needs \"type\"")?;
                let count = s.get("count").map(|c| self.int(c)).transpose()?;
                let value = read(at, ty, count.map(|c| c as usize))?;
                let saved = match (count, ty) {
                    (None, "cstr" | "hex") | (Some(_), _) => None,
                    _ => {
                        let mut b = peek(at, width(ty)?)?;
                        b.resize(8, 0);
                        Some(u64::from_le_bytes(b.try_into().unwrap()))
                    }
                };
                (value, saved)
            }
            "call" => {
                let f = self.int(field("fn")?)?;
                let mut args = [0u64; 16];
                if let Some(list) = s.get("args").and_then(Value::as_array) {
                    if list.len() > 16 {
                        return Err("at most 16 arguments".into());
                    }
                    for (slot, v) in args.iter_mut().zip(list) {
                        *slot = self.arg(v)?;
                    }
                }
                let (rax, xmm0) = unsafe { raw_call(f, &args) };
                let ret = s.get("ret").and_then(Value::as_str).unwrap_or("u64");
                let bits = if ret.starts_with('f') { xmm0 } else { rax };
                let value = match ret {
                    "void" => Value::Null,
                    "f32" => json!(f32::from_bits(bits as u32)),
                    "f64" => json!(f64::from_bits(bits)),
                    "bool" => json!(bits as u8 != 0),
                    "i32" => json!(bits as i32),
                    "u32" => json!(bits as u32),
                    "i64" => json!(bits as i64),
                    "u64" | "ptr" => json!(format!("{bits:#x}")),
                    "cstr" => read(bits, "cstr", None)?,
                    _ => return Err(format!("unknown return type {ret:?}")),
                };
                (value, Some(bits))
            }
            "stub" => {
                let f = self.int(field("fn")?)?;
                let ret = match s.get("ret") {
                    Some(v) => self.arg(v)?,
                    None => 0,
                };
                // mov rax, ret; movq xmm0, rax; ret
                let mut code = vec![0x48, 0xb8];
                code.extend(ret.to_le_bytes());
                code.extend([0x66, 0x48, 0x0f, 0x6e, 0xc0, 0xc3]);
                let old = peek(f, code.len())?;
                patch(f, &code)?;
                self.stubs.entry(f).or_insert(old);
                (Value::Null, None)
            }
            "unstub" => {
                let f = self.int(field("fn")?)?;
                let old = self.stubs.remove(&f).ok_or("not stubbed")?;
                patch(f, &old)?;
                (Value::Null, None)
            }
            _ => return Err(format!("unknown op {op:?}")),
        };
        if let Some(name) = name {
            self.names.insert(name.into(), saved.ok_or_else(|| format!("{op} gives nothing to name"))?);
        }
        Ok(value)
    }
}

fn patch(at: u64, code: &[u8]) -> Result<(), String> {
    let mut old = 0;
    if unsafe { VirtualProtect(at, code.len(), 0x40, &mut old) } == 0 {
        return Err(format!("cannot unprotect {}", to_ida(at)));
    }
    poke(at, code)?;
    unsafe {
        VirtualProtect(at, code.len(), old, &mut old);
        FlushInstructionCache(GetCurrentProcess(), at, code.len());
    }
    Ok(())
}

fn width(ty: &str) -> Result<usize, String> {
    Ok(match ty {
        "u8" | "i8" => 1,
        "u16" | "i16" => 2,
        "u32" | "i32" | "f32" => 4,
        "u64" | "i64" | "f64" | "ptr" => 8,
        _ => return Err(format!("unknown type {ty:?}")),
    })
}

/// `count` of `cstr` and `hex` is a length in bytes; of others, a number of values.
fn read(at: u64, ty: &str, count: Option<usize>) -> Result<Value, String> {
    if ty == "cstr" {
        let mut text = Vec::new();
        while text.len() < count.unwrap_or(4096) {
            match peek(at + text.len() as u64, 1)?[0] {
                0 => break,
                c => text.push(c),
            }
        }
        return Ok(json!(String::from_utf8_lossy(&text)));
    }
    if ty == "hex" {
        let bytes = peek(at, count.unwrap_or(16))?;
        return Ok(json!(bytes.iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(" ")));
    }
    let w = width(ty)?;
    let one = |b: &[u8]| {
        let mut full = [0; 8];
        full[..w].copy_from_slice(b);
        let n = u64::from_le_bytes(full);
        match ty {
            "f32" => json!(f32::from_bits(n as u32)),
            "f64" => json!(f64::from_bits(n)),
            "i8" => json!(n as i8),
            "i16" => json!(n as i16),
            "i32" => json!(n as i32),
            "i64" => json!(n as i64),
            "ptr" => json!(format!("{n:#x}")),
            _ => json!(n),
        }
    };
    let bytes = peek(at, w * count.unwrap_or(1))?;
    Ok(match count {
        None => one(&bytes),
        Some(_) => Value::Array(bytes.chunks(w).map(one).collect()),
    })
}

fn load() -> Result<Value, String> {
    unsafe {
        SetDllDirectoryA(format!("{GAME}\0").as_ptr());
        let path = format!("{GAME}\\plugins\\GameManagerVC64.dll\0");
        BASE = LoadLibraryExA(path.as_ptr(), std::ptr::null_mut(), 8);
        if BASE == 0 {
            return Err(format!("cannot load the DLL, error {}", GetLastError()));
        }
        // PE header: link time stamp and image size.
        let dword = |at: u64| peek(at, 4).map(|b| u32::from_le_bytes(b.try_into().unwrap()));
        let pe = BASE + u64::from(dword(BASE + 0x3c)?);
        let stamp = dword(pe + 8)?;
        let (base, size) = (BASE, u64::from(dword(pe + 0x50)?));
        SIZE = size;
        Ok(json!({ "stamp": format!("{stamp:#x}"), "size": format!("{size:#x}"), "base": format!("{base:#x}") }))
    }
}

fn main() {
    unsafe { SetUnhandledExceptionFilter(crashed) };
    match load() {
        Ok(info) => reply(json!({ "loaded": info })),
        Err(e) => return reply(json!({ "error": e })),
    }
    let mut state = State::default();
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        let steps: Vec<Value> = match serde_json::from_str(&line) {
            Ok(v) => v,
            Err(e) => {
                reply(json!({ "error": e.to_string() }));
                continue;
            }
        };
        let mut results = Vec::new();
        let mut error = None;
        for (i, step) in steps.iter().enumerate() {
            let done = step.as_object().ok_or_else(|| "step is not an object".to_string()).and_then(|s| state.step(s));
            match done {
                Ok(v) => results.push(v),
                Err(e) => {
                    error = Some(format!("step {i}: {e}"));
                    break;
                }
            }
        }
        let mut answer = json!({ "results": results });
        if let Some(e) = error {
            answer["error"] = json!(e);
        }
        reply(answer);
    }
}

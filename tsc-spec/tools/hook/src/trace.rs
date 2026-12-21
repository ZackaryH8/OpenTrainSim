//! Turns hook entries and exits into `.otst` records (rules: traces/README.md).

use crate::game::{Hook, Lua, LuaState, REGISTRARS, managers, tables};
use crate::win::*;
use alloc::borrow::ToOwned;
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::ffi::{CStr, c_char};

include!(concat!(env!("OUT_DIR"), "/api_names.rs"));

const MAX_STRING: usize = 256;
const FLUSH_AT: usize = 1 << 18;

const LUA_TSTRING: i32 = 4;

#[derive(Clone)]
enum Value {
    Nil,
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(String),
}

/// Which functions to log when a script calls them through `Call` or `SysCall`.
pub enum Calls {
    All,
    Named(BTreeSet<String>),
}

struct Script {
    n: u32,
    tag: String,
    lookups: BTreeSet<(String, bool)>,
    /// Name and stack height from the last successful prepare, until it is executed.
    prepared: Option<(String, i32)>,
}

/// A hooked function that is running.
struct Frame {
    /// Where its arguments are on the stack: identifies the frame, and orders nested ones.
    sp: usize,
    tag: String,
    label: String,
    detail: Detail,
}

enum Detail {
    /// Nothing to remember; on exit, log `ok` with no values.
    Plain,
    Create {
        lua: LuaState,
    },
    Load {
        lua: LuaState,
        t: u64,
        logged: bool,
        error: Option<String>,
    },
    Execute {
        lua: LuaState,
        height: i32,
        results: i32,
    },
    Call {
        lua: LuaState,
    },
}

pub struct Tracer {
    lua: Lua,
    base: usize,
    calls: Calls,
    file: Handle,
    buf: Vec<u8>,
    start: i64,
    freq: i64,
    next_script: u32,
    scripts: BTreeMap<usize, Script>,
    /// Script state object -> its Lua state.
    objects: BTreeMap<usize, usize>,
    threads: BTreeMap<u32, Vec<Frame>>,
    /// Thread -> the Lua state that made the last `Call` or `SysCall`.
    callers: BTreeMap<u32, usize>,
    /// Script number and place in `REGISTRARS` of the tables already logged.
    registered: BTreeSet<(u32, usize)>,
}

fn now() -> i64 {
    let mut t = 0;
    unsafe { QueryPerformanceCounter(&mut t) };
    t
}

/// Cuts to `MAX_STRING` bytes and replaces anything that is not UTF-8.
fn clean(bytes: &[u8]) -> String {
    let cut = &bytes[..bytes.len().min(MAX_STRING)];
    let mut s = String::from_utf8_lossy(cut).into_owned();
    if s.len() > MAX_STRING {
        let mut end = MAX_STRING;
        while !s.is_char_boundary(end) {
            end -= 1;
        }
        s.truncate(end);
    }
    s
}

unsafe fn c_bytes<'a>(p: *const c_char) -> &'a [u8] {
    if p.is_null() {
        b""
    } else {
        unsafe { CStr::from_ptr(p) }.to_bytes()
    }
}

/// Reads one value. The type is checked first, so nothing is converted in place.
/// `at` is counted from the bottom of the stack.
unsafe fn read_value(lua: &Lua, l: LuaState, at: i32) -> Value {
    unsafe {
        match (lua.type_of)(l, at) {
            1 => Value::Bool((lua.toboolean)(l, at) != 0),
            2 | 7 => Value::Str("<userdata>".to_owned()),
            3 => Value::Float((lua.tonumber)(l, at)),
            LUA_TSTRING => Value::Str(clean(c_bytes((lua.tostring)(l, at)))),
            5 => Value::Str("<table>".to_owned()),
            6 => Value::Str("<function>".to_owned()),
            8 => Value::Str("<thread>".to_owned()),
            _ => Value::Nil,
        }
    }
}

/// The values at stack places `from..=to`, oldest first.
unsafe fn read_values(lua: &Lua, l: LuaState, from: i32, to: i32) -> Vec<Value> {
    (from.max(1)..=to)
        .map(|i| unsafe { read_value(lua, l, i) })
        .collect()
}

fn file_stem(path: &str) -> &str {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    name.rsplit_once('.').map_or(name, |(stem, _)| stem)
}

/// Splits `name:Fn` at the last colon into (name, Fn).
fn split_target(target: &str) -> (&str, &str) {
    target.rsplit_once(':').unwrap_or(("", target))
}

impl Tracer {
    pub fn new(lua: Lua, base: usize, calls: Calls, file: Handle) -> Tracer {
        let mut freq = 0;
        unsafe { QueryPerformanceFrequency(&mut freq) };
        let mut buf = Vec::with_capacity(FLUSH_AT + 4096);
        buf.extend_from_slice(b"OTSTRACE");
        buf.extend_from_slice(&1u16.to_le_bytes());
        buf.extend_from_slice(&1u16.to_le_bytes()); // flags: arg0 is a script tag
        Tracer {
            lua,
            base,
            calls,
            file,
            buf,
            start: now(),
            freq,
            next_script: 1,
            scripts: BTreeMap::new(),
            objects: BTreeMap::new(),
            threads: BTreeMap::new(),
            callers: BTreeMap::new(),
            registered: BTreeSet::new(),
        }
    }

    pub fn flush(&mut self) {
        if self.file != INVALID_HANDLE && !self.buf.is_empty() && !write_all(self.file, &self.buf) {
            // Disk full or similar. Stop, or the buffer would grow without limit.
            unsafe { CloseHandle(self.file) };
            self.file = INVALID_HANDLE;
        }
        self.buf.clear();
    }

    fn clock(&self) -> u64 {
        ((now() - self.start) as i128 * 1_000_000 / self.freq as i128) as u64
    }

    fn record(&mut self, t: u64, is_return: bool, label: &str, tag: &str, args: &[Value]) {
        if self.file == INVALID_HANDLE {
            return;
        }
        fn put_str(b: &mut Vec<u8>, s: &str) {
            b.extend_from_slice(&(s.len() as u16).to_le_bytes());
            b.extend_from_slice(s.as_bytes());
        }
        let args = &args[..args.len().min(254)];
        let b = &mut self.buf;
        let at = b.len();
        b.extend_from_slice(&[0; 4]);
        b.extend_from_slice(&t.to_le_bytes());
        b.extend_from_slice(&unsafe { GetCurrentThreadId() }.to_le_bytes());
        b.push(is_return as u8);
        put_str(b, label);
        b.push(args.len() as u8 + 1);
        b.push(4);
        put_str(b, tag);
        for a in args {
            match a {
                Value::Nil => b.push(0),
                Value::Bool(v) => b.extend_from_slice(&[1, *v as u8]),
                Value::Int(v) => {
                    b.push(2);
                    b.extend_from_slice(&v.to_le_bytes());
                }
                Value::Float(v) => {
                    b.push(3);
                    b.extend_from_slice(&v.to_bits().to_le_bytes());
                }
                Value::Str(s) => {
                    b.push(4);
                    put_str(b, s);
                }
            }
        }
        let len = (b.len() - at - 4) as u32;
        b[at..at + 4].copy_from_slice(&len.to_le_bytes());
        if b.len() >= FLUSH_AT {
            self.flush();
        }
    }

    fn tag(&self, l: LuaState) -> String {
        self.scripts
            .get(&(l as usize))
            .map_or_else(|| "0:?".to_owned(), |s| s.tag.clone())
    }

    fn lua_of(&self, object: usize) -> LuaState {
        self.objects
            .get(&object)
            .map_or(core::ptr::null_mut(), |&l| l as LuaState)
    }

    fn push(&mut self, sp: usize, tag: String, label: String, detail: Detail) {
        let tid = unsafe { GetCurrentThreadId() };
        let f = Frame {
            sp,
            tag,
            label,
            detail,
        };
        self.threads.entry(tid).or_default().push(f);
    }

    /// Forgets frames that a Lua error has jumped past. The stack grows down, so a frame
    /// that is still running is above `sp`.
    fn drop_dead(&mut self, sp: usize, keep_equal: bool) -> Option<&mut Vec<Frame>> {
        let frames = self.threads.get_mut(&unsafe { GetCurrentThreadId() })?;
        while frames
            .last()
            .is_some_and(|f| f.sp < sp || (f.sp == sp && !keep_equal))
        {
            frames.pop();
        }
        Some(frames)
    }

    /// The path is only known once the loader is called, so `ScriptLoad` is logged here
    /// with the time `LoadScript` was entered. Later loads by the script itself don't count.
    fn script_path(&mut self, l: LuaState, path: String) {
        let tid = unsafe { GetCurrentThreadId() };
        let Some(f) = self.threads.get_mut(&tid).and_then(|f| f.last_mut()) else {
            return;
        };
        let Detail::Load { lua, t, logged, .. } = &mut f.detail else {
            return;
        };
        if *logged || *lua != l {
            return;
        }
        *logged = true;
        let t = *t;
        if let Some(s) = self.scripts.get_mut(&(l as usize)) {
            s.tag = format!("{}:{}", s.n, file_stem(&path));
            f.tag = s.tag.clone();
        }
        let tag = f.tag.clone();
        self.record(t, false, "ScriptLoad", &tag, &[Value::Str(path)]);
    }

    /// Keeps the message of a failed load. `LoadScript` removes it before returning.
    unsafe fn load_failed(&mut self, l: LuaState) {
        let lua = self.lua;
        let tid = unsafe { GetCurrentThreadId() };
        let Some(f) = self.threads.get_mut(&tid).and_then(|f| f.last_mut()) else {
            return;
        };
        if let Detail::Load {
            lua: owner, error, ..
        } = &mut f.detail
            && *owner == l
            && let Value::Str(s) = unsafe { read_value(&lua, l, (lua.gettop)(l)) }
        {
            *error = Some(s);
        }
    }

    /// Logs the function tables an object offers, once per script and object type.
    unsafe fn register(&mut self, entity: usize, t: u64) {
        let l = self.callers.get(&unsafe { GetCurrentThreadId() });
        let Some(s) = l.and_then(|l| self.scripts.get(l)) else {
            return;
        };
        let (n, tag) = (s.n, s.tag.clone());
        let mut new = Vec::new();
        unsafe {
            tables(self.base, entity, |i, first, count| {
                if self.registered.insert((n, i)) {
                    for k in 0..count.max(0) as usize {
                        new.push((i, clean(c_bytes(*first.add(2 * k) as *const c_char))));
                    }
                }
            })
        };
        for (i, name) in new {
            let values = [Value::Str(REGISTRARS[i].1.to_owned()), Value::Str(name)];
            self.record(t, false, "Register", &tag, &values);
        }
    }

    /// Logs the function tables of the managers behind `SysCall`, once per script and manager.
    unsafe fn register_managers(&mut self, list: usize, t: u64) {
        let l = self.callers.get(&unsafe { GetCurrentThreadId() });
        let Some(s) = l.and_then(|l| self.scripts.get(l)) else {
            return;
        };
        let (n, tag) = (s.n, s.tag.clone());
        let mut new = Vec::new();
        unsafe {
            managers(list, |name, table, functions| {
                if !functions.is_empty() && self.registered.insert((n, table)) {
                    let name = clean(c_bytes(name));
                    new.extend(functions.iter().map(|f| (name.clone(), clean(c_bytes(*f)))));
                }
            })
        };
        for (name, function) in new {
            self.record(
                t,
                false,
                "Register",
                &tag,
                &[Value::Str(name), Value::Str(function)],
            );
        }
    }

    /// # Safety
    /// `args` must point at the four register arguments of a call to the hooked function.
    pub unsafe fn enter(&mut self, hook: Hook, args: *const usize) {
        let t = self.clock();
        let sp = args as usize;
        let lua = self.lua;
        self.drop_dead(sp, false);
        let (a0, a1) = unsafe { (*args, *args.add(1)) };
        let l0 = a0 as LuaState;
        match hook {
            Hook::CreateLuaState => {
                let detail = Detail::Create {
                    lua: core::ptr::null_mut(),
                };
                self.push(sp, String::new(), String::new(), detail);
            }
            Hook::LoadScript => {
                let l = self.lua_of(a0);
                let tag = self.tag(l);
                let detail = Detail::Load {
                    lua: l,
                    t,
                    logged: false,
                    error: None,
                };
                self.push(sp, tag, "ScriptLoad".to_owned(), detail);
            }
            Hook::LoadBuffer => {
                let name = unsafe { *args.add(3) } as *const c_char;
                self.script_path(l0, clean(unsafe { c_bytes(name) }));
            }
            Hook::LoadFile => {
                self.script_path(l0, clean(unsafe { c_bytes(a1 as *const c_char) }));
            }
            Hook::ExecuteFunction => {
                let l = self.lua_of(a0);
                let script = self.scripts.get_mut(&(l as usize));
                // Without a prepare there is no function to run, so nothing to log.
                let Some((name, height)) = script.and_then(|s| s.prepared.take()) else {
                    return;
                };
                let tag = self.tag(l);
                let mut values = Vec::new();
                let label = if API_NAMES.binary_search(&name.as_str()).is_ok() {
                    name
                } else {
                    values.push(Value::Str(name));
                    "ScriptFn".to_owned()
                };
                unsafe { values.extend(read_values(&lua, l, height + 1, (lua.gettop)(l))) };
                self.record(t, false, &label, &tag, &values);
                let detail = Detail::Execute {
                    lua: l,
                    height,
                    results: a1 as i32,
                };
                self.push(sp, tag, label, detail);
            }
            Hook::UpdateScripts => {
                let phase = Value::Int(a1 as u32 as i64);
                self.record(t, false, "ScriptTick", "0:", &[phase]);
                self.push(sp, "0:".to_owned(), "ScriptTick".to_owned(), Detail::Plain);
            }
            Hook::LuaCall | Hook::LuaSysCall => unsafe {
                self.callers.insert(GetCurrentThreadId(), a0);
                let top = (lua.gettop)(l0);
                if top < 1 || (lua.type_of)(l0, 1) != LUA_TSTRING {
                    return;
                }
                let target = clean(c_bytes((lua.tostring)(l0, 1)));
                let (object, name) = split_target(&target);
                if let Calls::Named(names) = &self.calls
                    && !names.contains(name)
                {
                    return;
                }
                let tag = self.tag(l0);
                let mut values = Vec::new();
                let known = API_NAMES.binary_search(&name).is_ok();
                if !known {
                    values.push(Value::Str(name.to_owned()));
                }
                values.push(Value::Str(object.to_owned()));
                values.extend(read_values(&lua, l0, 2, top));
                let label = if known { name } else { "ScriptFn" }.to_owned();
                self.record(t, false, &label, &tag, &values);
                self.push(sp, tag, label, Detail::Call { lua: l0 });
            },
            Hook::EntityCall => unsafe { self.register(a0, t) },
            Hook::ManagerCall => unsafe { self.register_managers(a0, t) },
            Hook::Close => {
                self.callers.retain(|_, l| *l != a0);
                if let Some(s) = self.scripts.remove(&a0) {
                    self.objects.retain(|_, l| *l != a0);
                    self.record(t, false, "ScriptClose", &s.tag, &[]);
                }
            }
            Hook::PrepareFunction | Hook::Open | Hook::PCall => {}
        }
    }

    /// # Safety
    /// As for `enter`; `ret` is what the hooked function returned.
    pub unsafe fn exit(&mut self, hook: Hook, args: *const usize, ret: usize) {
        let t = self.clock();
        let sp = args as usize;
        let lua = self.lua;
        let (a0, a1) = unsafe { (*args, *args.add(1)) };
        // Functions that return a bool only set the low byte.
        let ok = ret as u8 != 0;
        let Some(frame) = self
            .drop_dead(sp, true)
            .and_then(|frames| frames.pop_if(|f| f.sp == sp))
        else {
            return unsafe { self.exit_unframed(hook, a0, a1, ret, t) };
        };

        let mut values = Vec::new();
        match frame.detail {
            Detail::Create { lua: l } => {
                if ok && !l.is_null() {
                    let n = self.next_script;
                    self.next_script += 1;
                    let tag = format!("{n}:?");
                    let s = Script {
                        n,
                        tag,
                        lookups: BTreeSet::new(),
                        prepared: None,
                    };
                    self.scripts.insert(l as usize, s);
                    self.objects.insert(a0, l as usize);
                }
                return;
            }
            Detail::Plain => values.push(Value::Str("ok".to_owned())),
            Detail::Load {
                t: entered,
                logged,
                error,
                ..
            } => {
                if !logged {
                    let none = [Value::Str(String::new())];
                    self.record(entered, false, "ScriptLoad", &frame.tag, &none);
                }
                if ok {
                    values.push(Value::Str("ok".to_owned()));
                } else {
                    values.push(Value::Str("error".to_owned()));
                    values.push(error.map_or(Value::Nil, Value::Str));
                }
            }
            Detail::Execute {
                lua: l,
                height,
                results,
            } => unsafe {
                // The function was at `height`. After a success the results start there;
                // after an error the message is there instead.
                let top = (lua.gettop)(l);
                if ok && top == height - 1 + results {
                    values.push(Value::Str("ok".to_owned()));
                    values.extend(read_values(&lua, l, height, top));
                } else {
                    values.push(Value::Str("error".to_owned()));
                    let is_message = top == height && (lua.type_of)(l, top) == LUA_TSTRING;
                    values.push(if is_message {
                        read_value(&lua, l, top)
                    } else {
                        Value::Nil
                    });
                }
            },
            Detail::Call { lua: l } => unsafe {
                values.push(Value::Str("ok".to_owned()));
                let top = (lua.gettop)(l);
                values.extend(read_values(&lua, l, top - ret as i32 + 1, top));
            },
        }
        self.record(t, true, &frame.label, &frame.tag, &values);
    }

    /// Exits of hooks that keep no frame of their own.
    unsafe fn exit_unframed(&mut self, hook: Hook, a0: usize, a1: usize, ret: usize, t: u64) {
        let lua = self.lua;
        match hook {
            Hook::Open => {
                let tid = unsafe { GetCurrentThreadId() };
                if let Some(f) = self.threads.get_mut(&tid).and_then(|f| f.last_mut())
                    && let Detail::Create { lua } = &mut f.detail
                {
                    *lua = ret as LuaState;
                }
            }
            Hook::PrepareFunction => {
                let found = ret as u8 != 0;
                let l = self.lua_of(a0);
                let Some(s) = self.scripts.get_mut(&(l as usize)) else {
                    return;
                };
                let name = clean(unsafe { c_bytes(a1 as *const c_char) });
                s.prepared = found.then(|| (name.clone(), unsafe { (lua.gettop)(l) }));
                if s.lookups.insert((name.clone(), found)) {
                    let tag = s.tag.clone();
                    let values = [Value::Str(name), Value::Bool(found)];
                    self.record(t, false, "Lookup", &tag, &values);
                }
            }
            Hook::LoadBuffer | Hook::LoadFile | Hook::PCall if ret as i32 != 0 => unsafe {
                self.load_failed(a0 as LuaState)
            },
            _ => {}
        }
    }
}

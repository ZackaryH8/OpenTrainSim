//! Trace hook for Train Simulator Classic. See README.md for how to use it and
//! traces/README.md ("Hook writer spec") for what it logs.
//!
//! The DLL poses as `version.dll`, which the game loads while starting. It waits for the
//! game's script module, hooks it before any script runs, and writes a `.otst` file.
#![no_std]
#![allow(static_mut_refs)]

extern crate alloc;

mod game;
mod patch;
mod trace;
mod win;

use alloc::collections::BTreeSet;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::arch::global_asm;
use core::ffi::c_void;
use core::ptr::null_mut;
use game::{HOOKS, Lua};
use trace::{Calls, Tracer};
use win::*;

static mut LOCK: usize = 0;
static mut TRACER: Option<Tracer> = None;
static mut SELF: *mut u8 = null_mut();

#[unsafe(no_mangle)]
unsafe extern "C" fn hook_enter(hook: u32, args: *const usize) {
    unsafe {
        AcquireSRWLockExclusive(&raw mut LOCK);
        if let Some(t) = &mut TRACER {
            t.enter(HOOKS[hook as usize].0, args);
        }
        ReleaseSRWLockExclusive(&raw mut LOCK);
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn hook_exit(hook: u32, args: *const usize, ret: usize) {
    unsafe {
        AcquireSRWLockExclusive(&raw mut LOCK);
        if let Some(t) = &mut TRACER {
            t.exit(HOOKS[hook as usize].0, args, ret);
        }
        ReleaseSRWLockExclusive(&raw mut LOCK);
    }
}

unsafe extern "C" fn flush_loop(_: *mut c_void) -> u32 {
    loop {
        unsafe {
            Sleep(500);
            AcquireSRWLockExclusive(&raw mut LOCK);
            if let Some(t) = &mut TRACER {
                t.flush();
            }
            ReleaseSRWLockExclusive(&raw mut LOCK);
        }
    }
}

/// The folder this DLL is in, with a trailing backslash.
fn own_folder() -> String {
    let mut buf = [0u16; 600];
    let n = unsafe { GetModuleFileNameW(SELF, buf.as_mut_ptr(), buf.len() as u32) } as usize;
    let path = String::from_utf16_lossy(&buf[..n.min(buf.len())]);
    path.rfind('\\')
        .map_or_else(String::new, |i| path[..=i].to_string())
}

struct Config {
    out: String,
    calls: Calls,
}

/// Reads `tsc-hook.ini` next to the DLL: `key = value` lines, `#` for comments.
fn read_config() -> Config {
    let folder = own_folder();
    let mut c = Config {
        out: folder.clone(),
        calls: Calls::Named(
            ["BeginUpdate", "EndUpdate", "SetControlValue"]
                .map(String::from)
                .into(),
        ),
    };
    let bytes = read_file(&format!("{folder}tsc-hook.ini")).unwrap_or_default();
    for line in String::from_utf8_lossy(&bytes).lines() {
        let line = line.trim();
        let Some((key, value)) = line.split_once('=').filter(|_| !line.starts_with('#')) else {
            continue;
        };
        let value = value.trim();
        match key.trim() {
            "out" if !value.is_empty() => {
                c.out = value.to_string();
                if !c.out.ends_with(['\\', '/']) {
                    c.out.push('\\');
                }
            }
            "calls" if value == "*" => c.calls = Calls::All,
            "calls" => {
                let names = value.split(',').map(|n| n.trim().to_string());
                c.calls = Calls::Named(names.filter(|n| !n.is_empty()).collect::<BTreeSet<_>>());
            }
            _ => {}
        }
    }
    c
}

/// Hooks the module, if it is the supported build. Writes the outcome to a small log next
/// to the capture, because there is no other way to see why nothing was captured.
unsafe fn attach(base: *mut u8) {
    let config = read_config();
    let mut t = SystemTime::default();
    unsafe { GetLocalTime(&mut t) };
    let name = format!(
        "{}capture-{:04}{:02}{:02}-{:02}{:02}{:02}",
        config.out, t.year, t.month, t.day, t.hour, t.minute, t.second
    );
    let log = create_new(&format!("{name}.log"));
    let say = |s: &str| {
        if log != INVALID_HANDLE {
            write_all(log, s.as_bytes());
            write_all(log, b"\r\n");
        }
    };
    unsafe {
        if !patch::is_supported(base) {
            say("not hooked: this is not the game build the hook was made for");
        } else {
            let file = create_new(&format!("{name}.otst"));
            if file == INVALID_HANDLE {
                say("not hooked: cannot create the .otst file");
            } else {
                TRACER = Some(Tracer::new(
                    Lua::at(base),
                    base as usize,
                    config.calls,
                    file,
                ));
                match patch::install(base) {
                    Ok(()) => {
                        say("hooked");
                        let h = CreateThread(null_mut(), 0, flush_loop, null_mut(), 0, null_mut());
                        CloseHandle(h);
                    }
                    Err(e) => {
                        TRACER = None;
                        CloseHandle(file);
                        say(&format!("not hooked: {e}"));
                    }
                }
            }
        }
        if log != INVALID_HANDLE {
            CloseHandle(log);
        }
    }
}

#[repr(C)]
struct UnicodeString {
    bytes: u16,
    max: u16,
    text: *const u16,
}

#[repr(C)]
struct DllNotification {
    flags: u32,
    full_name: *const UnicodeString,
    base_name: *const UnicodeString,
    base: *mut u8,
    size: u32,
}

/// Called by Windows after a DLL is mapped and before its own code runs.
unsafe extern "C" fn on_dll(reason: u32, data: *const DllNotification, _: *mut c_void) {
    const LOADED: u32 = 1;
    unsafe {
        if reason != LOADED || TRACER.is_some() {
            return;
        }
        let name = &*(*data).base_name;
        let name = core::slice::from_raw_parts(name.text, name.bytes as usize / 2);
        if String::from_utf16_lossy(name).eq_ignore_ascii_case(game::MODULE) {
            attach((*data).base);
        }
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn DllMain(module: *mut u8, reason: u32, _: *mut c_void) -> i32 {
    const DETACH: u32 = 0;
    const ATTACH: u32 = 1;
    unsafe {
        match reason {
            ATTACH => {
                SELF = module;
                // The script module itself imports version.dll, so it is normally mapped
                // by now but has not run yet. Otherwise wait for it.
                let base = GetModuleHandleW(wide(game::MODULE).as_ptr());
                if !base.is_null() {
                    attach(base);
                } else {
                    type Register = unsafe extern "C" fn(
                        u32,
                        unsafe extern "C" fn(u32, *const DllNotification, *mut c_void),
                        *mut c_void,
                        *mut *mut c_void,
                    ) -> i32;
                    let ntdll = GetModuleHandleW(wide("ntdll.dll").as_ptr());
                    let f = GetProcAddress(ntdll, c"LdrRegisterDllNotification".as_ptr() as _);
                    if !f.is_null() {
                        let mut cookie = null_mut();
                        let register = core::mem::transmute::<*mut c_void, Register>(f);
                        register(0, on_dll, null_mut(), &mut cookie);
                    }
                }
            }
            DETACH => {
                // Other threads are gone by now and may have died holding the lock.
                if TryAcquireSRWLockExclusive(&raw mut LOCK) != 0 {
                    if let Some(t) = &mut TRACER {
                        t.flush();
                    }
                    ReleaseSRWLockExclusive(&raw mut LOCK);
                }
            }
            _ => {}
        }
    }
    1
}

// Stand-ins for the real version.dll.

include!(concat!(env!("OUT_DIR"), "/exports.rs"));

static mut REAL: [usize; EXPORTS.len()] = [0; EXPORTS.len()];

/// The address of export `i` in the Windows version.dll.
#[unsafe(no_mangle)]
unsafe extern "C" fn real_export(i: u32) -> usize {
    let i = i as usize;
    unsafe {
        if REAL[i] == 0 {
            let mut buf = [0u16; 300];
            let n = GetSystemDirectoryW(buf.as_mut_ptr(), buf.len() as u32) as usize;
            let mut path: Vec<u16> = buf[..n].to_vec();
            path.extend(wide("\\version.dll"));
            let module = LoadLibraryW(path.as_ptr());
            let name = format!("{}\0", EXPORTS[i]);
            let f = if module.is_null() || module == SELF {
                null_mut()
            } else {
                GetProcAddress(module, name.as_ptr())
            };
            REAL[i] = if f.is_null() {
                missing_export as *const () as usize
            } else {
                f as usize
            };
        }
        REAL[i]
    }
}

/// Every version.dll function reports failure as 0.
extern "C" fn missing_export() -> usize {
    0
}

global_asm!(
    ".seh_proc forward_common",
    "forward_common:",
    "sub rsp, 0x48",
    ".seh_stackalloc 0x48",
    ".seh_endprologue",
    "mov [rsp + 0x20], rcx",
    "mov [rsp + 0x28], rdx",
    "mov [rsp + 0x30], r8",
    "mov [rsp + 0x38], r9",
    "mov ecx, eax",
    "call real_export",
    "mov rcx, [rsp + 0x20]",
    "mov rdx, [rsp + 0x28]",
    "mov r8, [rsp + 0x30]",
    "mov r9, [rsp + 0x38]",
    "add rsp, 0x48",
    "jmp rax",
    ".seh_endproc",
);
global_asm!(include_str!(concat!(env!("OUT_DIR"), "/forwards.s")));

//! Puts the hooks in place, and the assembly wrappers they lead to.
//!
//! A Lua error is a `longjmp` that unwinds every stack frame between the error and the
//! `pcall` that catches it. So no Rust frame may be on the stack while game code
//! runs: each wrapper is plain assembly with unwind data. It calls `hook_enter`, then
//! the original function, then `hook_exit`. After an error `hook_exit` never runs.

use crate::game::{At, FINGERPRINT, HOOK_COUNT, HOOKS};
use crate::win::*;
use core::arch::global_asm;
use core::ptr::{null_mut, read_unaligned, write_unaligned};

#[unsafe(no_mangle)]
static mut ORIGINALS: [usize; HOOK_COUNT] = [0; HOOK_COUNT];

unsafe extern "C" {
    static WRAPPERS: [usize; HOOK_COUNT];
}

// Stack in a wrapper: 0x00 space for the callee, 0x28 result, 0x58 return address,
// 0x60 the four register arguments, in the space the caller provides for them.
global_asm!(
    ".macro wrapper n",
    ".p2align 4",
    ".seh_proc wrapper_\\n",
    "wrapper_\\n:",
    "sub rsp, 0x58",
    ".seh_stackalloc 0x58",
    ".seh_endprologue",
    "mov [rsp + 0x60], rcx",
    "mov [rsp + 0x68], rdx",
    "mov [rsp + 0x70], r8",
    "mov [rsp + 0x78], r9",
    "mov ecx, \\n",
    "lea rdx, [rsp + 0x60]",
    "call hook_enter",
    "mov rcx, [rsp + 0x60]",
    "mov rdx, [rsp + 0x68]",
    "mov r8, [rsp + 0x70]",
    "mov r9, [rsp + 0x78]",
    "call qword ptr [rip + ORIGINALS + 8 * \\n]",
    "mov [rsp + 0x28], rax",
    "mov ecx, \\n",
    "lea rdx, [rsp + 0x60]",
    "mov r8, rax",
    "call hook_exit",
    "mov rax, [rsp + 0x28]",
    "add rsp, 0x58",
    "ret",
    ".seh_endproc",
    ".endm",
    ".irp n, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13",
    "wrapper \\n",
    ".endr",
    ".section .rdata,\"dr\"",
    ".p2align 3",
    ".globl WRAPPERS",
    "WRAPPERS:",
    ".irp n, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13",
    ".quad wrapper_\\n",
    ".endr",
    ".text",
);

/// True if the module is the supported build.
///
/// # Safety
/// `base` must be the base of a loaded module.
pub unsafe fn is_supported(base: *const u8) -> bool {
    unsafe {
        let pe = base.add(read_unaligned(base.add(0x3c) as *const u32) as usize);
        let stamp = read_unaligned(pe.add(8) as *const u32);
        let size = read_unaligned(pe.add(24 + 56) as *const u32);
        (stamp, size) == FINGERPRINT
    }
}

const RW: u32 = 0x04;
const RX: u32 = 0x20;
const RWX: u32 = 0x40;
const PAGE: usize = 0x1000;
/// Bytes of the near page used per hook: an absolute jump to the wrapper, then
/// the moved instructions and a jump back.
const STRIDE: usize = 64;

unsafe fn put_jump(at: *mut u8, to: usize) {
    unsafe {
        // jmp qword ptr [rip + 0]; the address follows.
        write_unaligned(at as *mut [u8; 6], [0xff, 0x25, 0, 0, 0, 0]);
        write_unaligned(at.add(6) as *mut usize, to);
    }
}

/// Finds a free page that a 32-bit jump can reach from the whole module.
unsafe fn near_page(base: *mut u8) -> *mut u8 {
    let mut at = base as usize;
    for _ in 0..0x4000 {
        at = match at.checked_sub(0x1_0000) {
            Some(a) if a > 0x1_0000 => a,
            _ => break,
        };
        let p = unsafe { VirtualAlloc(at as *mut u8, PAGE, 0x3000, RW) };
        if !p.is_null() {
            return p;
        }
    }
    null_mut()
}

/// Installs every hook, or none.
///
/// # Safety
/// `base` must be a module for which `is_supported` is true, and none of its code may be
/// running yet.
pub unsafe fn install(base: *mut u8) -> Result<(), &'static str> {
    unsafe {
        for (_, func, at) in HOOKS {
            if let At::Slot(slot) = at
                && read_unaligned(base.add(slot as usize) as *const usize)
                    != base as usize + func as usize
            {
                return Err("a virtual table slot does not hold the expected function");
            }
        }
        let page = near_page(base);
        if page.is_null() {
            return Err("no free memory near the module");
        }
        for (i, (_, func, at)) in HOOKS.into_iter().enumerate() {
            let target = base.add(func as usize);
            let jump = page.add(i * STRIDE);
            ORIGINALS[i] = match at {
                At::Slot(_) => target as usize,
                At::Entry(len) => {
                    let moved = jump.add(16);
                    core::ptr::copy_nonoverlapping(target, moved, len);
                    put_jump(moved.add(len), target as usize + len);
                    moved as usize
                }
            };
            put_jump(jump, WRAPPERS[i]);
        }
        let mut old = 0;
        if VirtualProtect(page, PAGE, RX, &mut old) == 0 {
            return Err("cannot make the jump page executable");
        }

        // Make everything writable first, so that a failure leaves the game untouched.
        let mut protection = [0u32; HOOK_COUNT];
        for (i, (_, func, at)) in HOOKS.into_iter().enumerate() {
            let (p, len, protect) = match at {
                At::Slot(slot) => (base.add(slot as usize), 8, RW),
                At::Entry(_) => (base.add(func as usize), 5, RWX),
            };
            if VirtualProtect(p, len, protect, &mut protection[i]) == 0 {
                return Err("cannot make the game's code writable");
            }
        }
        for (i, (_, func, at)) in HOOKS.into_iter().enumerate() {
            match at {
                At::Slot(slot) => {
                    write_unaligned(base.add(slot as usize) as *mut usize, WRAPPERS[i])
                }
                At::Entry(_) => {
                    let p = base.add(func as usize);
                    let jump = page.add(i * STRIDE) as isize;
                    *p = 0xe9;
                    write_unaligned(p.add(1) as *mut i32, (jump - (p as isize + 5)) as i32);
                }
            }
        }
        // Newest first: hooks that share a page each saved the protection they found.
        for (i, (_, func, at)) in HOOKS.into_iter().enumerate().rev() {
            let (p, len) = match at {
                At::Slot(slot) => (base.add(slot as usize), 8),
                At::Entry(_) => (base.add(func as usize), 5),
            };
            VirtualProtect(p, len, protection[i], &mut old);
            FlushInstructionCache(GetCurrentProcess(), p, len);
        }
        Ok(())
    }
}

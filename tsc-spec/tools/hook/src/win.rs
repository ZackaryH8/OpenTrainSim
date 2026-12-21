//! The few Windows calls the hook needs, plus what `no_std` leaves out: an allocator,
//! memory routines and a panic handler.

use alloc::vec::Vec;
use core::alloc::{GlobalAlloc, Layout};
use core::ffi::c_void;

pub type Handle = *mut c_void;
pub const INVALID_HANDLE: Handle = -1isize as Handle;

#[repr(C)]
#[derive(Default)]
pub struct SystemTime {
    pub year: u16,
    pub month: u16,
    pub day_of_week: u16,
    pub day: u16,
    pub hour: u16,
    pub minute: u16,
    pub second: u16,
    pub ms: u16,
}

#[link(name = "kernel32", kind = "raw-dylib")]
unsafe extern "C" {
    pub fn GetModuleHandleW(name: *const u16) -> *mut u8;
    pub fn GetModuleFileNameW(module: *mut u8, buf: *mut u16, len: u32) -> u32;
    pub fn GetSystemDirectoryW(buf: *mut u16, len: u32) -> u32;
    pub fn LoadLibraryW(name: *const u16) -> *mut u8;
    pub fn GetProcAddress(module: *mut u8, name: *const u8) -> *mut c_void;
    pub fn VirtualAlloc(at: *mut u8, size: usize, kind: u32, protect: u32) -> *mut u8;
    pub fn VirtualProtect(at: *mut u8, size: usize, protect: u32, old: *mut u32) -> i32;
    pub fn GetCurrentProcess() -> Handle;
    pub fn FlushInstructionCache(process: Handle, at: *const u8, size: usize) -> i32;
    pub fn GetCurrentThreadId() -> u32;
    pub fn CreateThread(
        attrs: *const c_void,
        stack: usize,
        start: unsafe extern "C" fn(*mut c_void) -> u32,
        arg: *mut c_void,
        flags: u32,
        tid: *mut u32,
    ) -> Handle;
    pub fn CloseHandle(h: Handle) -> i32;
    pub fn Sleep(ms: u32);
    pub fn QueryPerformanceCounter(v: *mut i64) -> i32;
    pub fn QueryPerformanceFrequency(v: *mut i64) -> i32;
    pub fn GetLocalTime(t: *mut SystemTime);
    pub fn AcquireSRWLockExclusive(lock: *mut usize);
    pub fn TryAcquireSRWLockExclusive(lock: *mut usize) -> u8;
    pub fn ReleaseSRWLockExclusive(lock: *mut usize);
    fn CreateFileW(
        name: *const u16,
        access: u32,
        share: u32,
        security: *const c_void,
        disposition: u32,
        flags: u32,
        template: Handle,
    ) -> Handle;
    fn ReadFile(h: Handle, buf: *mut u8, len: u32, done: *mut u32, ov: *mut c_void) -> i32;
    fn WriteFile(h: Handle, buf: *const u8, len: u32, done: *mut u32, ov: *mut c_void) -> i32;
    fn GetProcessHeap() -> Handle;
    fn HeapAlloc(heap: Handle, flags: u32, size: usize) -> *mut u8;
    fn HeapReAlloc(heap: Handle, flags: u32, p: *mut u8, size: usize) -> *mut u8;
    fn HeapFree(heap: Handle, flags: u32, p: *mut u8) -> i32;
    fn TerminateProcess(process: Handle, code: u32) -> i32;
}

/// UTF-16 with a terminating zero.
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// Creates a new file. Fails if it already exists.
pub fn create_new(path: &str) -> Handle {
    const GENERIC_WRITE: u32 = 0x4000_0000;
    const SHARE_READ: u32 = 1;
    const CREATE_NEW: u32 = 1;
    let p = wide(path);
    let none = core::ptr::null_mut();
    unsafe {
        CreateFileW(
            p.as_ptr(),
            GENERIC_WRITE,
            SHARE_READ,
            none,
            CREATE_NEW,
            0x80,
            none,
        )
    }
}

pub fn read_file(path: &str) -> Option<Vec<u8>> {
    const GENERIC_READ: u32 = 0x8000_0000;
    const OPEN_EXISTING: u32 = 3;
    let p = wide(path);
    let none = core::ptr::null_mut();
    let h = unsafe { CreateFileW(p.as_ptr(), GENERIC_READ, 1, none, OPEN_EXISTING, 0x80, none) };
    if h == INVALID_HANDLE {
        return None;
    }
    let mut out = Vec::new();
    let mut buf = [0u8; 1024];
    loop {
        let mut n = 0;
        let ok = unsafe { ReadFile(h, buf.as_mut_ptr(), buf.len() as u32, &mut n, none) };
        if ok == 0 || n == 0 {
            break;
        }
        out.extend_from_slice(&buf[..n as usize]);
    }
    unsafe { CloseHandle(h) };
    Some(out)
}

pub fn write_all(h: Handle, mut data: &[u8]) -> bool {
    while !data.is_empty() {
        let mut n = 0;
        let len = data.len().min(1 << 20) as u32;
        let ok = unsafe { WriteFile(h, data.as_ptr(), len, &mut n, core::ptr::null_mut()) };
        if ok == 0 || n == 0 {
            return false;
        }
        data = &data[n as usize..];
    }
    true
}

struct ProcessHeap;

// Heap blocks are 16-byte aligned on x64, which covers everything used here.
unsafe impl GlobalAlloc for ProcessHeap {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        debug_assert!(l.align() <= 16);
        unsafe { HeapAlloc(GetProcessHeap(), 0, l.size()) }
    }
    unsafe fn dealloc(&self, p: *mut u8, _: Layout) {
        unsafe { HeapFree(GetProcessHeap(), 0, p) };
    }
    unsafe fn realloc(&self, p: *mut u8, _: Layout, size: usize) -> *mut u8 {
        unsafe { HeapReAlloc(GetProcessHeap(), 0, p, size) }
    }
}

#[global_allocator]
static HEAP: ProcessHeap = ProcessHeap;

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    unsafe { TerminateProcess(GetCurrentProcess(), 0xE0) };
    loop {}
}

// Symbols the compiler expects from a C runtime.
#[unsafe(no_mangle)]
static _fltused: i32 = 0;

/// Named by the prebuilt `core`; never called, because nothing here unwinds.
#[unsafe(no_mangle)]
extern "C" fn __CxxFrameHandler3() -> ! {
    panic!()
}

core::arch::global_asm!(
    ".globl memcpy",
    "memcpy:",
    ".globl memmove",
    "memmove:",
    "mov rax, rcx",
    "mov r9, rdi",
    "mov r10, rsi",
    "mov rdi, rcx",
    "mov rsi, rdx",
    "mov rcx, r8",
    "mov r11, rdi",
    "sub r11, rsi",
    "cmp r11, r8",
    "jb 2f",
    "rep movsb",
    "jmp 3f",
    "2:", // overlapping with the destination above the source: copy backwards
    "lea rdi, [rdi + rcx - 1]",
    "lea rsi, [rsi + rcx - 1]",
    "std",
    "rep movsb",
    "cld",
    "3:",
    "mov rdi, r9",
    "mov rsi, r10",
    "ret",
    ".globl memset",
    "memset:",
    "mov r9, rcx",
    "mov r10, rdi",
    "mov rdi, rcx",
    "mov eax, edx",
    "mov rcx, r8",
    "rep stosb",
    "mov rdi, r10",
    "mov rax, r9",
    "ret",
    ".globl memcmp",
    "memcmp:",
    "xor r9d, r9d",
    "2:",
    "cmp r9, r8",
    "je 3f",
    "movzx eax, byte ptr [rcx + r9]",
    "movzx r10d, byte ptr [rdx + r9]",
    "inc r9",
    "sub eax, r10d",
    "je 2b",
    "ret",
    "3:",
    "xor eax, eax",
    "ret",
    ".globl strlen",
    "strlen:",
    "xor eax, eax",
    "2:",
    "cmp byte ptr [rcx + rax], 0",
    "je 3f",
    "inc rax",
    "jmp 2b",
    "3:",
    "ret",
    // Touches each page of a new stack frame of rax bytes; changes no registers.
    ".globl __chkstk",
    "__chkstk:",
    "push rcx",
    "push rax",
    "lea rcx, [rsp + 24]",
    "2:",
    "cmp rax, 0x1000",
    "jb 3f",
    "sub rcx, 0x1000",
    "test [rcx], rcx",
    "sub rax, 0x1000",
    "jmp 2b",
    "3:",
    "sub rcx, rax",
    "test [rcx], rcx",
    "pop rax",
    "pop rcx",
    "ret",
);

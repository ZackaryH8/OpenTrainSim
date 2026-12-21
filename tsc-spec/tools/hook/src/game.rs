//! Where things are in the supported game build (`GameManagerVC64.dll`, 64-bit).
//!
//! Only addresses, relative to the module base. Names are the IDB names used in
//! traces/README.md. Another build of the DLL fails the fingerprint and is left alone.

use core::ffi::{c_char, c_int, c_void};

pub const MODULE: &str = "GameManagerVC64.dll";
/// PE header fields: link time stamp and image size.
pub const FINGERPRINT: (u32, u32) = (0x68f7_3e30, 0x027a_6000);

/// How a hook is put in place.
#[derive(Clone, Copy)]
pub enum At {
    /// Replace the pointer in this virtual table slot.
    Slot(u32),
    /// Overwrite this many bytes at the start of the function. They must be whole
    /// instructions that do not depend on their address.
    Entry(usize),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u32)]
pub enum Hook {
    CreateLuaState,
    LoadScript,
    PrepareFunction,
    ExecuteFunction,
    UpdateScripts,
    LuaCall,
    LuaSysCall,
    Open,
    Close,
    LoadBuffer,
    LoadFile,
    PCall,
    EntityCall,
    ManagerCall,
}

pub const HOOK_COUNT: usize = 14;

/// In `Hook` order: (hook, function, how).
pub const HOOKS: [(Hook, u32, At); HOOK_COUNT] = [
    (Hook::CreateLuaState, 0xd0c300, At::Slot(0x12af9b8)),
    (Hook::LoadScript, 0xd0c530, At::Slot(0x12af9c8)),
    (Hook::PrepareFunction, 0xd0ca40, At::Slot(0x12af9d0)),
    (Hook::ExecuteFunction, 0xd0cdf0, At::Slot(0x12af9f8)),
    (Hook::UpdateScripts, 0xd03760, At::Slot(0x12aeb88)),
    (Hook::LuaCall, 0xd0e440, At::Entry(5)),
    (Hook::LuaSysCall, 0xd0e590, At::Entry(7)),
    (Hook::Open, 0x104b930, At::Entry(5)),
    (Hook::Close, 0x104b8c0, At::Entry(5)),
    (Hook::LoadBuffer, 0x1063460, At::Entry(9)),
    (Hook::LoadFile, 0x1063490, At::Entry(11)),
    (Hook::PCall, 0x104c350, At::Entry(6)),
    (Hook::EntityCall, 0x6fb0d0, At::Entry(7)),
    (Hook::ManagerCall, 0x6d9ea0, At::Entry(5)),
];

pub type LuaState = *mut c_void;

/// Lua 5.0 API functions inside the game, used to read values. None of them raises an
/// error or changes the stack when used as in `trace::read_value`.
#[derive(Clone, Copy)]
pub struct Lua {
    pub gettop: unsafe extern "C" fn(LuaState) -> c_int,
    pub type_of: unsafe extern "C" fn(LuaState, c_int) -> c_int,
    pub tonumber: unsafe extern "C" fn(LuaState, c_int) -> f64,
    pub toboolean: unsafe extern "C" fn(LuaState, c_int) -> c_int,
    pub tostring: unsafe extern "C" fn(LuaState, c_int) -> *const c_char,
}

impl Lua {
    /// # Safety
    /// `base` must be the base of the module that matched `FINGERPRINT`.
    pub unsafe fn at(base: *mut u8) -> Lua {
        use core::mem::transmute;
        unsafe {
            Lua {
                gettop: transmute::<*mut u8, _>(base.add(0x104bff0)),
                type_of: transmute::<*mut u8, _>(base.add(0x104cd90)),
                tonumber: transmute::<*mut u8, _>(base.add(0x104cbf0)),
                toboolean: transmute::<*mut u8, _>(base.add(0x104cb90)),
                tostring: transmute::<*mut u8, _>(base.add(0x104cca0)),
            }
        }
    }
}

/// Functions that hand out an object type's table of script functions, with the object
/// type as named in specs/lua-api/README.md. They only return a pointer and a count.
pub const REGISTRARS: [(u32, &str); 18] = [
    (0x6fb600, "Any entity"),
    (0x8ea5a0, "Model nodes (any rendered object)"),
    (0x8f0570, "Animated model"),
    (0x8f9f40, "Position/orientation"),
    (0x9b3ab0, "Scenario-placed animated model"),
    (0x9bc550, "Point light child"),
    (0x9be9c0, "Spot light child"),
    (0x9e6960, "Camera"),
    (0xae3370, "Signal"),
    (0xb05a20, "Level crossing"),
    (0xb50ef0, "Particle emitter child"),
    (0xba9f50, "Cab controls"),
    (0xbca120, "Engine (adds to rail vehicle)"),
    (0xbcd5c0, "Engine simulation"),
    (0xbd2fb0, "Engine simulation sub-component"),
    (0xc0d230, "Rail vehicle (all)"),
    (0xd07340, "Scripted scenery object"),
    (0xd1cac0, "Sound component"),
];

/// An entity offers its own table, then those of the parts in its part list.
const ENTITY_TABLE_SLOT: usize = 0x138;
const PART_TABLE_SLOT: usize = 0x58;
const PART_LIST: usize = 0x30;
const MAX_PARTS: usize = 256;

/// Calls `found` with each known function table of an entity: its place in `REGISTRARS`,
/// the first entry and the count. An entry is a name pointer and a code pointer.
///
/// # Safety
/// `base` as in `Lua::at`; `entity` must be the object of a running `EntityCall`.
pub unsafe fn tables(base: usize, entity: usize, mut found: impl FnMut(usize, *const usize, i32)) {
    let mut visit = |object: usize, slot: usize| unsafe {
        if object == 0 {
            return;
        }
        let f = *((*(object as *const usize) + slot) as *const usize);
        let Some(i) = REGISTRARS
            .iter()
            .position(|(at, _)| base + *at as usize == f)
        else {
            return;
        };
        let f: unsafe extern "C" fn(usize, *mut *const usize) -> c_int = core::mem::transmute(f);
        let mut first = core::ptr::null();
        let count = f(object, &mut first);
        if !first.is_null() {
            found(i, first, count);
        }
    };
    visit(entity, ENTITY_TABLE_SLOT);
    let list = (entity + PART_LIST) as *const usize;
    let (from, to) = unsafe { (*list, *list.add(1)) };
    let parts = to.saturating_sub(from) / 8;
    if from != 0 && parts <= MAX_PARTS {
        for i in 0..parts {
            visit(unsafe { *(from as *const usize).add(i) }, PART_TABLE_SLOT);
        }
    }
}

const MANAGER_NAME_SLOT: usize = 0x20;
const MAX_MANAGERS: usize = 1024;

/// Calls `found` with the name of each manager that `SysCall` can reach, the address of its
/// function table (only for telling tables apart), and its function names.
///
/// # Safety
/// `managers` must be the first argument of a running `ManagerCall`.
pub unsafe fn managers(
    managers: usize,
    mut found: impl FnMut(*const c_char, usize, &[*const c_char]),
) {
    unsafe {
        let head = *(managers as *const usize);
        if head == 0 {
            return;
        }
        let mut node = *(head as *const usize);
        for _ in 0..MAX_MANAGERS {
            if node == head || node == 0 {
                return;
            }
            let holder = *((node + 0x10) as *const usize);
            let object = if holder == 0 {
                0
            } else {
                *((holder + 0x18) as *const usize)
            };
            if object != 0 {
                let f = *((*(object as *const usize) + MANAGER_NAME_SLOT) as *const usize);
                let f: unsafe extern "C" fn(usize) -> usize = core::mem::transmute(f);
                let table = f(object);
                if table != 0 {
                    let count = *((table + 8) as *const u32) as usize;
                    let first = *((table + 0x10) as *const usize);
                    let mut names = alloc::vec::Vec::new();
                    if first != 0 && count <= MAX_MANAGERS {
                        for k in 0..count {
                            let name = *((first + 16 * k) as *const usize);
                            if name != 0 {
                                names.push((name + 0x14) as *const c_char);
                            }
                        }
                    }
                    found(*(table as *const *const c_char), table, &names);
                }
            }
            node = *(node as *const usize);
        }
    }
}

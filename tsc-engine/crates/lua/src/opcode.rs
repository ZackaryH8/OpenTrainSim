//! Lua 5.0.2 instruction set, laid out `[A:8][B:9][C:9][OP:6]` from the top bit down
//! (checked against the game's compiled scripts). `Bx` is the 18 bits under `A`.

pub const MOVE: u32 = 0;
pub const LOADK: u32 = 1;
pub const LOADBOOL: u32 = 2;
pub const LOADNIL: u32 = 3;
pub const GETUPVAL: u32 = 4;
pub const GETGLOBAL: u32 = 5;
pub const GETTABLE: u32 = 6;
pub const SETGLOBAL: u32 = 7;
pub const SETUPVAL: u32 = 8;
pub const SETTABLE: u32 = 9;
pub const NEWTABLE: u32 = 10;
pub const SELF: u32 = 11;
pub const ADD: u32 = 12;
pub const SUB: u32 = 13;
pub const MUL: u32 = 14;
pub const DIV: u32 = 15;
pub const POW: u32 = 16;
pub const UNM: u32 = 17;
pub const NOT: u32 = 18;
pub const CONCAT: u32 = 19;
pub const JMP: u32 = 20;
pub const EQ: u32 = 21;
pub const LT: u32 = 22;
pub const LE: u32 = 23;
pub const TEST: u32 = 24;
pub const CALL: u32 = 25;
pub const TAILCALL: u32 = 26;
pub const RETURN: u32 = 27;
pub const FORLOOP: u32 = 28;
pub const TFORLOOP: u32 = 29;
pub const TFORPREP: u32 = 30;
pub const SETLIST: u32 = 31;
pub const SETLISTO: u32 = 32;
pub const CLOSE: u32 = 33;
pub const CLOSURE: u32 = 34;

/// Operands at or above this index a constant instead of a register.
pub const MAXSTACK: u32 = 250;
pub const MAXARG_C: u32 = 511;
pub const MAXARG_BX: u32 = (1 << 18) - 1;
pub const MAXARG_SBX: i32 = (MAXARG_BX >> 1) as i32;
/// Table fields stored per `SETLIST`.
pub const FPF: u32 = 32;

pub fn op(i: u32) -> u32 {
    i & 0x3f
}
pub fn a(i: u32) -> usize {
    (i >> 24) as usize
}
pub fn b(i: u32) -> usize {
    ((i >> 15) & 0x1ff) as usize
}
pub fn c(i: u32) -> usize {
    ((i >> 6) & 0x1ff) as usize
}
pub fn bx(i: u32) -> usize {
    ((i >> 6) & MAXARG_BX) as usize
}
pub fn sbx(i: u32) -> i32 {
    bx(i) as i32 - MAXARG_SBX
}

pub fn abc(op: u32, a: usize, b: usize, c: usize) -> u32 {
    op | ((c as u32) << 6) | ((b as u32) << 15) | ((a as u32) << 24)
}
pub fn abx(op: u32, a: usize, bx: usize) -> u32 {
    op | ((bx as u32) << 6) | ((a as u32) << 24)
}
pub fn asbx(op: u32, a: usize, sbx: i32) -> u32 {
    abx(op, a, (sbx + MAXARG_SBX) as usize)
}
pub fn set_sbx(i: u32, sbx: i32) -> u32 {
    (i & !(MAXARG_BX << 6)) | (((sbx + MAXARG_SBX) as u32) << 6)
}

pub const NAMES: [&str; 35] = [
    "MOVE",
    "LOADK",
    "LOADBOOL",
    "LOADNIL",
    "GETUPVAL",
    "GETGLOBAL",
    "GETTABLE",
    "SETGLOBAL",
    "SETUPVAL",
    "SETTABLE",
    "NEWTABLE",
    "SELF",
    "ADD",
    "SUB",
    "MUL",
    "DIV",
    "POW",
    "UNM",
    "NOT",
    "CONCAT",
    "JMP",
    "EQ",
    "LT",
    "LE",
    "TEST",
    "CALL",
    "TAILCALL",
    "RETURN",
    "FORLOOP",
    "TFORLOOP",
    "TFORPREP",
    "SETLIST",
    "SETLISTO",
    "CLOSE",
    "CLOSURE",
];

/// One-line disassembly, for tests and the example tool.
pub fn disasm(i: u32) -> String {
    let o = op(i);
    let name = NAMES.get(o as usize).copied().unwrap_or("???");
    match o {
        LOADK | GETGLOBAL | SETGLOBAL | SETLIST | SETLISTO | CLOSURE => {
            format!("{name:<9} {} {}", a(i), bx(i))
        }
        JMP | FORLOOP | TFORPREP => format!("{name:<9} {} {}", a(i), sbx(i)),
        _ => format!("{name:<9} {} {} {}", a(i), b(i), c(i)),
    }
}

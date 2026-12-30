//! Names in "attempt to index/call" errors: local, global, field and method, from source and from a
//! hand-built compiled chunk. A value that can't be traced keeps the old message.

use lua::Lua;
use lua::opcode::*;

/// Checks that running `src` fails with `test:1: {msg}`.
fn error_is(src: &str, msg: &str) {
    let mut l = Lua::new();
    let f = l.load(src.as_bytes(), "=test").unwrap();
    let err = l.call(f, vec![]).unwrap_err();
    assert_eq!(err.text(), format!("test:1: {msg}"), "{src}");
}

#[test]
fn names_of_locals_globals_fields_and_methods() {
    error_is(
        "local t t.x = 1",
        "attempt to index local `t' (a nil value)",
    );
    error_is(
        "local a = print a = nil a()",
        "attempt to call local `a' (a nil value)",
    );
    error_is(
        "undefined()",
        "attempt to call global `undefined' (a nil value)",
    );
    error_is("return g.x", "attempt to index global `g' (a nil value)");
    error_is(
        "local t = {} t.f()",
        "attempt to call field `f' (a nil value)",
    );
    error_is(
        "local t = {} t:m()",
        "attempt to call method `m' (a nil value)",
    );
    // a local copied from a field is named as the local
    error_is(
        "x = {} local t = x.y t.z = 1",
        "attempt to index local `t' (a nil value)",
    );
}

#[test]
fn names_in_arithmetic_and_concatenation() {
    error_is(
        "return x + 1",
        "attempt to perform arithmetic on global `x' (a nil value)",
    );
    error_is(
        "local a return 2 * a",
        "attempt to perform arithmetic on local `a' (a nil value)",
    );
    error_is(
        "local t = {} return 1 - t.n",
        "attempt to perform arithmetic on field `n' (a nil value)",
    );
    error_is(
        "return -undefined_var",
        "attempt to perform arithmetic on global `undefined_var' (a nil value)",
    );
    error_is(
        "return 'a' .. undefined_var",
        "attempt to concatenate global `undefined_var' (a nil value)",
    );
    error_is(
        "return g .. 'x'",
        "attempt to concatenate global `g' (a nil value)",
    );
    error_is(
        "local s = 'a' return s .. nilglobal .. 'c'",
        "attempt to concatenate global `nilglobal' (a nil value)",
    );
    // a value that is not still in its operand register has no name
    error_is(
        "return (function() end)() + 1",
        "attempt to perform arithmetic on a nil value",
    );
    error_is(
        "return 'a' .. (function() end)()",
        "attempt to concatenate a nil value",
    );
}

/// A constant of a hand-built function.
enum K {
    Num(f64),
    Str(&'static str),
}

/// Lua 5.0 layout with 4-byte ints and instructions, 8-byte numbers, no debug information (no
/// local names, no upvalue names) and no nested functions.
fn stripped_chunk(code: &[u32], k: &[K]) -> Vec<u8> {
    fn int(out: &mut Vec<u8>, n: usize) {
        out.extend((n as u32).to_le_bytes());
    }
    let mut out = b"\x1bLua".to_vec();
    out.extend([0x50, 1, 4, 4, 4, 6, 8, 9, 9, 8]);
    out.extend(31415926.5358979f64.to_le_bytes());
    int(&mut out, 0); // source name: the loader's chunk name is used
    int(&mut out, 1);
    out.extend([0, 0, 0, 10]); // nups, numparams, vararg, maxstack
    int(&mut out, code.len());
    for _ in code {
        int(&mut out, 1); // line info
    }
    int(&mut out, 0); // local variables
    int(&mut out, 0); // upvalue names
    int(&mut out, k.len());
    for c in k {
        match c {
            K::Num(n) => {
                out.push(3);
                out.extend(n.to_le_bytes());
            }
            K::Str(s) => {
                out.push(4);
                int(&mut out, s.len() + 1);
                out.extend(s.as_bytes());
                out.push(0);
            }
        }
    }
    int(&mut out, 0); // nested functions
    int(&mut out, code.len());
    for i in code {
        out.extend(i.to_le_bytes());
    }
    out
}

#[test]
fn stripped_chunk_can_name_the_wrong_thing() {
    // x = {}; local t = x.y; t.z = 1, with register 0 for t and no local names. The register was
    // last set by GETTABLE "y", so the error names `field y'. Lua 5.0 does the same: without
    // local info it traces the register the same way.
    let code = [
        abc(NEWTABLE, 0, 0, 0),
        abx(SETGLOBAL, 0, 0),
        abx(GETGLOBAL, 0, 0),
        abc(GETTABLE, 0, 0, 251),
        abc(SETTABLE, 0, 252, 253),
        abc(RETURN, 0, 1, 0),
    ];
    let k = [K::Str("x"), K::Str("y"), K::Str("z"), K::Num(1.0)];
    let mut l = Lua::new();
    let f = l.load(&stripped_chunk(&code, &k), "=test").unwrap();
    let msg = l.call(f, vec![]).unwrap_err().text();
    assert_eq!(msg, "test:1: attempt to index field `y' (a nil value)");
}

#[test]
fn upvalues_and_call_results_stay_unnamed() {
    // Lua 5.0 has no upvalue names: `f` is an upvalue inside `g`
    error_is(
        "local f local function g() f() end g()",
        "attempt to call a nil value",
    );
    // the callee is the result of a call, which has no name
    error_is("(function() end)()()", "attempt to call a nil value");
}

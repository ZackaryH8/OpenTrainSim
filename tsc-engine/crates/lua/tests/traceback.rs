//! Tracebacks of uncaught errors: the frames an error unwound, innermost first. The error values
//! that scripts see are unchanged.

use lua::Lua;
use lua::{Throw, Value};

/// Runs `src` as chunk `test` and returns the uncaught error with its traceback.
fn run(src: &str) -> (Lua, Throw) {
    let mut l = Lua::new();
    let f = l.load(src.as_bytes(), "=test").unwrap();
    let err = l.call(f, vec![]).unwrap_err();
    (l, err)
}

#[test]
fn nested_functions_give_their_lines_innermost_first() {
    let (mut l, err) = run("local function inner() error('boom') end\n\
         local function outer() inner() end\n\
         outer()");
    assert_eq!(err.text(), "test:1: boom");
    assert_eq!(
        l.take_traceback(),
        [
            "  test:1: in function <test:1>",
            "  test:2: in function <test:2>",
            "  test:3: in main chunk",
        ]
    );
    assert!(l.take_traceback().is_empty(), "taking clears the trace");
}

#[test]
fn an_error_through_a_native_callback_keeps_the_inner_frames() {
    let (mut l, err) = run("local t = {1, 2}\n\
         table.sort(t, function(a, b) error('cmp') end)");
    assert_eq!(err.text(), "test:2: cmp");
    assert_eq!(
        l.take_traceback(),
        ["  test:2: in function <test:2>", "  test:2: in main chunk",]
    );
}

#[test]
fn pcall_returns_the_same_message_and_leaves_no_trace() {
    let mut l = Lua::new();
    let f = l
        .load(b"return pcall(function() error('boom') end)", "=test")
        .unwrap();
    let r = l.call(f, vec![]).unwrap();
    assert_eq!(r[0].to_display(), "false");
    assert_eq!(r[1].to_display(), "test:1: boom");
    assert!(l.take_traceback().is_empty());
}

#[test]
fn a_caught_error_does_not_leak_into_a_later_one() {
    let (mut l, err) = run("pcall(function() error('a') end)\n\
         local function f() error('b') end\n\
         f()");
    assert_eq!(err.text(), "test:2: b");
    assert_eq!(
        l.take_traceback(),
        ["  test:2: in function <test:2>", "  test:3: in main chunk",]
    );
}

#[test]
fn a_non_string_error_object_keeps_its_identity() {
    let mut l = Lua::new();
    let f = l
        .load(
            b"local t = {} return pcall(function() error(t) end)",
            "=test",
        )
        .unwrap();
    let r = l.call(f, vec![]).unwrap();
    assert!(matches!(r[1], Value::Table(_)));
}

#[test]
fn a_deep_stack_gives_a_short_trace() {
    let (mut l, err) = run("local function f() return 1 + f() end f()");
    assert!(err.text().contains("stack overflow"));
    let lines = l.take_traceback();
    assert!(lines.len() <= 23, "{} lines", lines.len());
    assert!(lines.iter().any(|x| x.contains("frames skipped")));
}

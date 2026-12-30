//! The limit on calls from native code, which each Lua thread has to itself.

use lua::Lua;

fn result(script: &str) -> String {
    let mut lua = Lua::new();
    let main = lua.load(script.as_bytes(), "=test").expect("compiles");
    let results = lua.call(main, Vec::new()).expect("runs");
    results[0].to_display()
}

/// The main chunk is the first call and the 200th fails, so 198 fit inside it.
#[test]
fn the_200th_call_fails() {
    let deep = "local n = 0
        local function deeper() n = n + 1 pcall(deeper) end
        pcall(deeper) return n";
    assert_eq!(result(deep), "198");
}

/// A coroutine starts afresh, and leaves what was open before as it was.
#[test]
fn a_coroutine_counts_its_own() {
    let deep = "local n = 0
        local function deeper() n = n + 1 pcall(deeper) end
        coroutine.wrap(function() pcall(deeper) end)()
        local inside = n
        n = 0 pcall(deeper) return inside * 1000 + n";
    assert_eq!(result(deep), "199198");
}

/// The error says where in the script only if the interpreter itself makes the call.
#[test]
fn the_error_names_the_line_of_a_metamethod_only() {
    let by_pcall = "local last
        local function deeper() local ok, e = pcall(deeper) last = last or e end
        deeper() return last";
    assert_eq!(result(by_pcall), "C stack overflow");
    let by_index = "local t = {}
        setmetatable(t, { __index = function(t, k) return t[k + 1] end })
        local ok, e = pcall(function() return t[1] end) return e";
    assert_eq!(result(by_index), "test:2: C stack overflow");
}

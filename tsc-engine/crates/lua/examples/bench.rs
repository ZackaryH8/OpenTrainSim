//! Rough speed check: `cargo run -rp lua --example bench`
use std::time::Instant;

fn time(name: &str, src: &str) {
    let mut l = lua::Lua::new();
    l.out = Box::new(|_| {});
    let f = l.load(src.as_bytes(), "=bench").unwrap();
    let t = Instant::now();
    l.call(f, vec![]).unwrap();
    println!("{name:<12} {:>8.1} ms", t.elapsed().as_secs_f64() * 1000.0);
}

fn main() {
    time(
        "loop-add",
        "local x = 0 for i = 1, 10000000 do x = x + i end",
    );
    time(
        "calls",
        "local function f(a) return a + 1 end local x = 0 for i = 1, 5000000 do x = f(x) end",
    );
    time(
        "fib(30)",
        "local function fib(n) if n < 2 then return n end return fib(n-1) + fib(n-2) end fib(30)",
    );
    time(
        "table",
        "local t = {} for i = 1, 2000000 do t[i] = i end local s = 0 for i = 1, 2000000 do s = s + t[i] end",
    );
    time(
        "strings",
        "local t = {} for i = 1, 200000 do t[i] = 'k' .. i end local n = 0 for i, v in ipairs(t) do n = n + string.len(v) end",
    );
    time(
        "hash",
        "local t = {} for i = 1, 200000 do t['k' .. i] = i end local s = 0 for k, v in pairs(t) do s = s + v end",
    );
}

//! Behaviour of the interpreter, checked by running small scripts and reading what they print.

use std::cell::RefCell;
use std::rc::Rc;

fn run(src: &str) -> String {
    let out = Rc::new(RefCell::new(Vec::<String>::new()));
    let mut l = lua::Lua::new();
    let sink = out.clone();
    l.out = Box::new(move |s| sink.borrow_mut().push(s.to_string()));
    let f = l
        .load(src.as_bytes(), "=test")
        .unwrap_or_else(|e| panic!("compile: {e}\n{src}"));
    if let Err(e) = l.call(f, vec![]) {
        out.borrow_mut().push(format!("ERROR {}", e.text()));
    }

    out.borrow().join("\n")
}

macro_rules! check {
    ($name:ident, $src:expr, $want:expr) => {
        #[test]
        fn $name() {
            assert_eq!(run($src), $want);
        }
    };
}

check!(
    arithmetic,
    "print(1+2*3, 7/2, 2^10, -3+1, 10-4-3)",
    "7\t3.5\t1024\t-2\t3"
);
check!(
    single_precision,
    "print(16777216 + 1 == 16777216, 1/3)",
    "true\t0.33333334326744"
);
check!(
    concat_numbers,
    "print(1 .. 2, 'a' .. 1.5 .. 'b')",
    "12\ta1.5b"
);
check!(
    string_coercion,
    "print('10' + 5, '0x10' + 0, 10 .. '')",
    "15\t16\t10"
);
check!(
    comparison,
    "print(1 < 2, 'a' < 'b', 2 >= 3, 1 == 1.0, 'x' ~= 'y', nil == false)",
    "true\ttrue\tfalse\ttrue\ttrue\tfalse"
);
check!(
    logic,
    "print(1 and 2, nil and 1, false or 'x', nil or false, not nil, 1 and nil or 3)",
    "2\tnil\tx\tfalse\ttrue\t3"
);
check!(
    and_or_into_local,
    "local a = 5 local b = a and a + 1 or 0 print(b) local c = nil c = c or 7 print(c)",
    "6\n7"
);
check!(
    locals_scope,
    "local x = 1 do local x = 2 print(x) end print(x)",
    "2\n1"
);
check!(
    multiple_assign,
    "local a, b, c = 1, 2 print(a, b, c) a, b = b, a print(a, b)",
    "1\t2\tnil\n2\t1"
);
check!(
    assign_order,
    "local i = 1 local a = {} i, a[i] = i + 1, 20 print(i, a[1], a[2])",
    "2\t20\tnil"
);
check!(
    while_loop,
    "local i = 0 while i < 3 do i = i + 1 end print(i)",
    "3"
);
check!(
    repeat_scope,
    "local n = 0 repeat local k = n n = n + 1 until k >= 2 print(n)",
    "3"
);
check!(
    numeric_for,
    "for i = 1, 3 do io = i end local s = 0 for i = 10, 1, -3 do s = s + i end print(io, s)",
    "3\t22"
);
check!(
    for_float,
    "local n = 0 for x = 0, 1, 0.25 do n = n + 1 end print(n)",
    "5"
);
check!(
    for_break,
    "for i = 1, 10 do if i == 4 then break end last = i end print(last)",
    "3"
);
check!(
    pairs_order,
    "local t = {10, 20, 30, x = 1} local n = 0 for k, v in pairs(t) do n = n + v end print(n)",
    "61"
);
check!(
    ipairs,
    "local s = '' for i, v in ipairs({'a', 'b', nil, 'd'}) do s = s .. i .. v end print(s)",
    "1a2b"
);
check!(
    for_over_table_5_0,
    "local n = 0 for k, v in {1, 2, 3} do n = n + v end print(n)",
    "6"
);
check!(
    closures_in_loop,
    "local fs = {} for i = 1, 3 do fs[i] = function() return i end end print(fs[1](), fs[2](), fs[3]())",
    "1\t2\t3"
);
check!(
    closure_counter,
    "local function mk() local n = 0 return function() n = n + 1 return n end end local a, b = mk(), mk() print(a(), a(), b())",
    "1\t2\t1"
);
check!(
    shared_upvalue,
    "local function mk() local n = 0 return function() n = n + 1 return n end, function() return n end end local inc, get = mk() inc() inc() print(get())",
    "2"
);
check!(
    recursion,
    "local function f(n) if n <= 1 then return 1 end return n * f(n - 1) end print(f(5))",
    "120"
);
check!(
    tail_call_deep,
    "local function f(n) if n == 0 then return 'done' end return f(n - 1) end print(f(100000))",
    "done"
);
check!(
    varargs,
    "local function f(...) return arg.n, arg[1], arg[2] end print(f(1, 2, 3))",
    "3\t1\t2"
);
check!(
    varargs_fixed,
    "local function f(a, ...) return a, arg.n end print(f(1, 2, 3))",
    "1\t2"
);
check!(
    multiple_returns,
    "local function f() return 1, 2, 3 end local a, b = f() print(a, b, f()) print((f()))",
    "1\t2\t1\t2\t3\n1"
);
check!(
    table_constructor,
    "local t = {1, 2, 3, n = 4, [10] = 5, f = function() return 6 end} print(t[3], t.n, t[10], t.f())",
    "3\t4\t5\t6"
);
check!(
    table_ctor_multi,
    "local function f() return 7, 8, 9 end local t = {f()} local u = {f(), f()} print(table.getn(t), table.getn(u))",
    "3\t4"
);
check!(
    big_table_ctor,
    "local t = {1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19,20,21,22,23,24,25,26,27,28,29,30,31,32,33,34,35} print(table.getn(t), t[32], t[35])",
    "35\t32\t35"
);
check!(
    methods,
    "local o = {v = 3} function o:get(x) return self.v + x end print(o:get(4))",
    "7"
);
check!(
    string_methods,
    "print(('abc'):upper(), ('x'):rep(3))",
    "ABC\txxx"
);
check!(
    metatable_index,
    "local base = {x = 1} local t = setmetatable({}, {__index = base}) print(t.x, rawget(t, 'x'))",
    "1\tnil"
);
check!(
    metatable_newindex,
    "local t = setmetatable({}, {__newindex = function(t, k, v) rawset(t, k, v * 2) end}) t.a = 5 print(t.a)",
    "10"
);
check!(
    metatable_arith,
    "local mt = {__add = function(a, b) return a.v + b.v end} local a = setmetatable({v = 1}, mt) local b = setmetatable({v = 2}, mt) print(a + b)",
    "3"
);
check!(
    metatable_call,
    "local t = setmetatable({}, {__call = function(self, x) return x * 2 end}) print(t(21))",
    "42"
);
check!(
    metatable_eq_lt,
    "local mt = {__eq = function() return true end, __lt = function() return true end} local a, b = setmetatable({}, mt), setmetatable({}, mt) print(a == b, a < b)",
    "true\ttrue"
);
check!(
    metatable_concat_unm,
    "local mt = {__concat = function(a, b) return 'cat' end, __unm = function() return 'neg' end} local a = setmetatable({}, mt) print(a .. 'x', -a)",
    "cat\tneg"
);
check!(
    pcall_ok,
    "print(pcall(function(a, b) return a + b end, 1, 2))",
    "true\t3"
);
check!(
    pcall_error,
    "print(pcall(function() error('boom') end))",
    "false\ttest:1: boom"
);
check!(
    error_table,
    "local ok, e = pcall(error, {code = 7}) print(ok, e.code)",
    "false\t7"
);
check!(error_level0, "print(pcall(error, 'x', 0))", "false\tx");
check!(
    runtime_errors,
    "print(pcall(function() return nil + 1 end)) print(pcall(function() local t t.x = 1 end)) print(pcall(function() undefined() end))",
    "false\ttest:1: attempt to perform arithmetic on a nil value\nfalse\ttest:1: attempt to index local `t' (a nil value)\nfalse\ttest:1: attempt to call global `undefined' (a nil value)"
);
check!(
    compare_error,
    "print(pcall(function() return 1 < 'x' end))",
    "false\ttest:1: attempt to compare number with string"
);
check!(
    assert_fail,
    "print(pcall(function() assert(false, 'msg') end)) print(pcall(function() assert(nil) end))",
    "false\ttest:1: msg\nfalse\ttest:1: assertion failed!"
);
check!(
    error_unwinds_upvalues,
    "local f do local x = 1 f = function() return x end local ok = pcall(function() local y = 2 error('e') end) x = 5 end print(f())",
    "5"
);
check!(
    coroutine_basic,
    "local co = coroutine.create(function(a, b) local c = coroutine.yield(a + b) local d, e = coroutine.yield(c * 2) return d + e end) print(coroutine.resume(co, 1, 2)) print(coroutine.resume(co, 10)) print(coroutine.resume(co, 3, 4)) print(coroutine.resume(co)) print(coroutine.status(co))",
    "true\t3\ntrue\t20\ntrue\t7\nfalse\tcannot resume dead coroutine\ndead"
);
check!(
    coroutine_wrap,
    "local gen = coroutine.wrap(function() for i = 1, 3 do coroutine.yield(i) end end) print(gen(), gen(), gen())",
    "1\t2\t3"
);
check!(
    coroutine_yield_in_pcall,
    "local co = coroutine.create(function() print(pcall(coroutine.yield, 1)) return 'done' end) print(coroutine.resume(co)) print(coroutine.resume(co))",
    "false\tattempt to yield across metamethod/C-call boundary\ntrue\tdone\nfalse\tcannot resume dead coroutine"
);
check!(
    coroutine_yield_in_pcall_function,
    "local co = coroutine.create(function() print(pcall(function() coroutine.yield(1) end)) return 'done' end) print(coroutine.resume(co))",
    "false\tattempt to yield across metamethod/C-call boundary\ntrue\tdone"
);
check!(
    coroutine_yield_in_metamethod,
    "local co = coroutine.create(function() local t = setmetatable({}, {__index = function(t, k) return coroutine.yield(k) end}) return t.x end) print(coroutine.resume(co))",
    "false\tattempt to yield across metamethod/C-call boundary"
);
check!(
    coroutine_yield_in_sort,
    "local co = coroutine.create(function() local t = {3, 1, 2} table.sort(t, function(a, b) coroutine.yield() return a < b end) end) print(coroutine.resume(co))",
    "false\tattempt to yield across metamethod/C-call boundary"
);
check!(
    coroutine_yield_in_native_metamethod,
    "local co = coroutine.create(function() local t = setmetatable({}, {__index = coroutine.yield}) return t.x end) print(coroutine.resume(co))",
    "false\tattempt to yield across metamethod/C-call boundary"
);
check!(
    coroutine_error,
    "local co = coroutine.create(function() error('bad') end) print(coroutine.resume(co))",
    "false\ttest:1: bad"
);
check!(
    coroutine_reads_creator_local,
    "local x = 5 local co = coroutine.create(function() return x end) print(coroutine.resume(co))",
    "true\t5"
);
check!(
    coroutine_writes_creator_local,
    "local x = 1 local co = coroutine.create(function() x = 7 coroutine.yield() x = x + 1 end) coroutine.resume(co) print(x) coroutine.resume(co) print(x)",
    "7\n8"
);
check!(
    coroutine_local_out_of_scope,
    "local co local function make() local y = 9 co = coroutine.create(function() return y end) end make() print(coroutine.resume(co))",
    "true\t9"
);
check!(
    coroutine_nested_creator_local,
    "local x = 3 local outer = coroutine.create(function() local inner = coroutine.create(function() x = x + 10 return x end) return coroutine.resume(inner) end) print(coroutine.resume(outer)) print(x)",
    "true\ttrue\t13\n13"
);
check!(
    coroutine_nested_middle_local,
    "local outer = coroutine.create(function() local y = 4 local inner = coroutine.create(function() return y * 2 end) return coroutine.resume(inner) end) print(coroutine.resume(outer))",
    "true\ttrue\t8"
);
check!(
    coroutine_wrap_creator_local,
    "local x = 6 local gen = coroutine.wrap(function() coroutine.yield(x) x = x + 1 coroutine.yield(x) end) print(gen(), gen(), x)",
    "6\t7\t7"
);
check!(
    coroutine_dead_keeps_local,
    "local co = coroutine.create(function() local z = 2 f = function() return z end error('x') end) coroutine.resume(co) print(f())",
    "2"
);
check!(
    coroutine_own_local_after_yield,
    "local co = coroutine.create(function() local n = 1 f = function() return n end coroutine.yield() n = 5 return f() end) coroutine.resume(co) print(coroutine.resume(co))",
    "true\t5"
);
check!(
    coroutine_suspended_local_read_outside,
    "local co = coroutine.create(function() local n = 1 f = function() return n end n = 2 coroutine.yield() n = 3 coroutine.yield() end) coroutine.resume(co) print(f()) coroutine.resume(co) print(f())",
    "2\n3"
);
check!(
    coroutine_suspended_local_written_outside,
    "local co = coroutine.create(function() local n = 1 s = function(v) n = v end coroutine.yield() return n end) coroutine.resume(co) s(9) print(coroutine.resume(co))",
    "true\t9"
);

check!(
    str_len_sub,
    "print(string.len('hello'), string.sub('hello', 2, 4), string.sub('hello', -3), string.sub('hello', 4, 100), string.sub('hello', 3, 2) == '')",
    "5\tell\tllo\tlo\ttrue"
);
check!(
    str_find_plain,
    "print(string.find('hello world', 'wor')) print(string.find('hello', 'xyz')) print(string.find('a.b', '.', 1, true))",
    "7\t9\nnil\n2\t2"
);
check!(
    str_find_pattern,
    "print(string.find('hello 123', '%d+')) print(string.find('key=val', '(%w+)=(%w+)'))",
    "7\t9\n1\t7\tkey\tval"
);
check!(
    str_gsub,
    "print(string.gsub('hello world', 'o', '0')) print(string.gsub('abc', '%w', '%0%0')) print(string.gsub('hello', '(l)(l)', '%2-%1'))",
    "hell0 w0rld\t2\naabbcc\t3\nhel-lo\t1"
);
check!(
    str_gsub_fn_table,
    "print(string.gsub('$a $b', '%$(%w+)', {a = 1, b = 'two'})) print(string.gsub('abc', '.', function(c) return c:upper() end))",
    "1 two\t2\nABC\t3"
);
check!(
    str_gfind,
    "local s = '' for w in string.gfind('one two three', '%a+') do s = s .. w:sub(1, 1) end print(s)",
    "ott"
);
check!(
    str_patterns,
    "print(string.find('  x', '^%s*')) print(string.find('f(a(b)c)d', '%b()')) print(string.gsub('THE (quick) fox', '%((%w+)%)', '<%1>'))",
    "1\t2\n2\t8\nTHE <quick> fox\t1"
);
check!(
    str_byte_char,
    "print(string.byte('A'), string.char(72, 105), string.byte('abc', 1, 3))",
    "65\tHi\t97\t98\t99"
);
check!(
    str_format,
    "print(string.format('%d %5.2f %s %x %05d %-4d|', 42, 3.14159, 'hi', 255, 42, 7))",
    "42  3.14 hi ff 00042 7   |"
);
check!(
    str_format_g,
    "print(string.format('%g %g %g', 0.5, 1e10, 100), string.format('%q', 'a\"b'))",
    "0.5 1e+10 100\t\"a\\\"b\""
);
check!(
    str_rep_reverse,
    "print(string.rep('ab', 3), string.reverse('abc'), string.lower('ABC'))",
    "ababab\tcba\tabc"
);
check!(
    tostring_tonumber,
    "print(tostring(12), tostring(nil), tostring(true), tonumber('12'), tonumber('x'), tonumber('ff', 16), tonumber('  5  '))",
    "12\tnil\ttrue\t12\tnil\t255\t5"
);
check!(
    type_names,
    "print(type(nil), type(1), type('s'), type({}), type(print), type(function() end), type(coroutine.create(print)))",
    "nil\tnumber\tstring\ttable\tfunction\tfunction\tthread"
);

check!(
    math_basic,
    "print(math.floor(3.7), math.ceil(3.2), math.abs(-2), math.max(1, 5, 3), math.min(4, 2), math.sqrt(16), math.mod(7, 3))",
    "3\t4\t2\t5\t2\t4\t1"
);
check!(
    math_float,
    "print(math.sin(0), math.cos(0), math.pi > 3.14, math.floor(-0.5))",
    "0\t1\ttrue\t-1"
);
check!(
    math_random_range,
    "math.randomseed(1) local ok = true for i = 1, 100 do local r = math.random(1, 6) if r < 1 or r > 6 or r ~= math.floor(r) then ok = false end end print(ok)",
    "true"
);

check!(
    table_insert_remove,
    "local t = {1, 2, 3} table.insert(t, 4) table.insert(t, 1, 0) print(table.concat(t, ',')) print(table.remove(t), table.remove(t, 1), table.concat(t, ','))",
    "0,1,2,3,4\n4\t0\t1,2,3"
);
check!(
    table_sort,
    "local t = {5, 2, 8, 1} table.sort(t) print(table.concat(t, ' ')) table.sort(t, function(a, b) return a > b end) print(table.concat(t, ' '))",
    "1 2 5 8\n8 5 2 1"
);
check!(
    table_sort_strings,
    "local t = {'pear', 'apple', 'fig'} table.sort(t) print(table.concat(t, ' '))",
    "apple fig pear"
);
check!(
    table_getn_foreach,
    "local t = {3, 4} local s = 0 table.foreach(t, function(k, v) s = s + v end) print(table.getn(t), s)",
    "2\t7"
);
check!(unpack, "print(unpack({1, 2, 3}))", "1\t2\t3");
check!(
    next_removal_during_traversal,
    "local t = {a = 1, b = 2, c = 3} for k in pairs(t) do t[k] = nil end print(next(t))",
    "nil"
);
check!(
    nil_key_error,
    "print(pcall(function() local t = {} t[nil] = 1 end))",
    "false\ttest:1: table index is nil"
);
check!(
    loadstring,
    "local f = loadstring('return 1 + 1') print(f()) print(loadstring('x ='))",
    "2\nnil\t[string \"x =\"]:1: unexpected symbol near '<eof>'"
);
check!(
    globals_table,
    "x = 5 print(_G.x, _G['x']) _G.y = 6 print(y)",
    "5\t5\n6"
);
check!(
    long_string_comment,
    "--[[ comment\nspanning ]] print([[a\nb]]) -- line comment",
    "a\nb"
);
check!(
    escapes,
    r#"print('a\tb\65\n' == 'a' .. string.char(9) .. 'bA' .. string.char(10), '\\')"#,
    "true\t\\"
);
check!(
    upvalue_in_while,
    "local t = {} local i = 1 while i <= 3 do local j = i t[i] = function() return j end i = i + 1 end print(t[1](), t[2](), t[3]())",
    "1\t2\t3"
);
check!(
    break_closes_upvalue,
    "local f for i = 1, 5 do local v = i * 10 f = function() return v end if i == 3 then break end end print(f())",
    "30"
);
check!(
    number_keys,
    "local t = {} t[1.5] = 'a' t['1'] = 'b' t[1] = 'c' print(t[1.5], t['1'], t[1])",
    "a\tb\tc"
);
check!(
    deep_recursion_error,
    "local function f() return 1 + f() end print(pcall(f))",
    "false\ttest:1: stack overflow"
);

fn tmp(name: &str) -> String {
    format!("{}/{name}", env!("CARGO_TARGET_TMPDIR")).replace('\\', "/")
}

#[test]
fn io_writes_reads_and_tests_for_files() {
    let p = tmp("io_test.txt");
    let src = format!(
        r#"
local f = io.open('{p}', 'w')
f:write('one\n', 2, '\ntext')
f:close()
local r = io.open('{p}', 'r')
print(r:read('*l'), r:read('*n'), r:read('*a'))
r:close()
print(io.type(r), io.type(io.stdout), io.type(5))
local n = 0
for line in io.lines('{p}') do n = n + 1 end
print(n)
print(io.open('{p}.missing', 'r'))
local g = io.open('{p}', 'r')
print(g:seek('end'), g:seek('set', 4), g:read(1))
"#
    );
    let out = run(&src);
    let missing = format!("nil\t{p}.missing: No such file or directory\t2");
    assert_eq!(
        out,
        format!("one\t2\t\ntext\nclosed file\tfile\tnil\n3\n{missing}\n10\t4\t2")
            .replace("2\t\ntext", "2\t\ntext")
    );
}

#[test]
fn closed_files_raise() {
    let p = tmp("io_closed.txt");
    let out = run(&format!(
        "local f = io.open('{p}', 'w') f:close() print(pcall(f.write, f, 'x'))"
    ));
    assert_eq!(out, "false\ttest:1: attempt to use a closed file");
}

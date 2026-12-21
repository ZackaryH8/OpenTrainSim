# traces/

Binary hook logs captured from the running game. Files are `*.otst` and are
**gitignored** — never commit them and never print them raw. Read them only
through `tools/tq`, which prints summaries.

Name files `<subsystem>-<scenario>-<YYYYMMDD>.otst`, e.g. `lifecycle-idle-20261218.otst`.

## Format `.otst` v1 (all integers little-endian)

Header (12 bytes):

| Field | Type | Value |
|---|---|---|
| magic | 8 bytes | `OTSTRACE` |
| version | u16 | 1 |
| flags | u16 | bit 0: arg0 of every record is a script tag (see the hook writer spec); other bits 0 |

Then zero or more records:

| Field | Type | Meaning |
|---|---|---|
| body_len | u32 | bytes in the rest of this record |
| t_us | u64 | microseconds since capture start |
| tid | u32 | thread id |
| kind | u8 | 0 = call (args are inputs), 1 = return (args are return values) |
| name_len | u16 | |
| name | utf-8 | hook label — use the **public Lua API name** where one exists |
| argc | u8 | |
| args | argc × value | |

Value = 1 tag byte + payload:

| Tag | Type | Payload |
|---|---|---|
| 0 | nil | — |
| 1 | bool | u8 |
| 2 | int | i64 |
| 3 | float | f64 |
| 4 | string | u16 len + utf-8 bytes |

A truncated final record (game crashed mid-write) is reported by tq and ignored.

`tq demo <out.otst>` writes a small synthetic file for testing tq itself; with
`--tagged` its records carry script tags and `ScriptTick`s.

## Hook writer spec (T03)

What the hook must log. The hook itself is in `tools/hook/` (T12). Function
names below are IDB names in the 64-bit `GameManagerVC64.dll`. Found by
static analysis, and confirmed to work in the running game on 2026-12-18.

### Rules for every record

1. **arg0 is always the script tag**, a string `<n>:<file stem>`, e.g.
   `12:Class47_EngineScript`. `n` counts up from 1, one per Lua state created, and
   is never reused in a capture. A reloaded script gets a new Lua state, so a new
   tag. Use `0:?` if the state is unknown, and `0:` for records that belong
   to no script. Real arguments start at arg1.
2. Set header flags bit 0 to 1 to say that rule 1 applies (0 = no script tags,
   as in plain `tq demo` files). Without this bit `tq` cannot tell scripts apart.
3. Labels are the public names in specs/lua-api/README.md, or the marker labels
   below. A function that is in neither is logged as `ScriptFn`, with its name as arg1.
4. Every return record has the same label and arg0 as its call, then arg1 = status
   `"ok"` or `"error"`. After `ok` come the returned values, in order. After `error`
   comes the Lua error message.
5. Calls nest, also within one script. Match returns to calls with a per-thread
   stack. A Lua error can jump past an inner hook, so when an outer call
   returns, drop any unmatched inner calls. Those have no return record.
6. Records from one thread are written in the order they happened. Each record
   is written whole, under one lock. `t_us` comes from a monotonic clock, read on entry
   for calls and on exit for returns.

### Values

| Lua value | Log as |
|---|---|
| number | float (tag 3), always. Lua 5.0 has no integer type, so never guess one |
| string | string, cut to 256 bytes |
| nil, boolean | nil, bool |
| table, function, userdata, thread | string `<table>`, `<function>`, ... (never an address) |

- Strings must be valid UTF-8; replace bad bytes. `tq` stops reading the file at the
  first record it cannot parse.
- Check the value's type before reading it. Reading a number as a string changes
  it in place on the Lua stack. Leave the stack exactly as found.

### Entry points for T02

| Label | Hook at | Records | Args after the tag |
|---|---|---|---|
| `ScriptLoad` | `cScriptState::LoadScript` (loads the file and runs its top level) | call + return | call: script path |
| `ScriptClose` | `lua_close`, for known script states only | call | none |
| `Lookup` | `cScriptState::PrepareFunction` | call; only the first time for each (script, name, result) | name, found (bool) |
| the callback's name | `cScriptState::ExecuteFunction` | call + return | call: the callback's arguments |
| `ScriptTick` | `cScriptManager::UpdateScripts` | call + return, tag `0:` | call: tick phase (int) |
| `BeginUpdate`, `EndUpdate`, `SetControlValue` | `cScriptState::Lua_Call`, `cScriptState::Lua_SysCall` | call + return | call: target, then the function's arguments |

Also hook `cScriptState::CreateLuaState`, without logging, to assign `n`. The file stem is
known at `LoadScript`. Forget the state at `lua_close`, because addresses get reused.

**Callbacks.** Every game-to-script callback goes through prepare, push arguments,
execute, so these two hooks cover all 23 callbacks.

- The name is only known at prepare. Remember it per script and take it
  at execute entry, before any nested call can replace it.
- The argument count is the growth of the Lua stack between the end of prepare
  and the start of execute. Arguments are the top values, oldest first.
- Read returned values straight after execute, before the game removes them. The count is
  what the game *asked for*: a missing value appears as nil. `Initialise` asks for
  one, `Update` for none. A nil here does not prove that the script returned nil.
- A callback the script does not define is never executed. It shows up only as
  `Lookup` with found = false.
- One script calling a function in another script uses the same path. It appears as
  a `Call` in the first script with a nested callback or `ScriptFn` record in the second.

**Calls from scripts.** `Call("name:Fn", ...)` is logged with label `Fn`, arg1 =
everything before the last `:` (empty string if none), then the remaining arguments.
Which labels to log is a setting. For T02, use only the three above. T04–T10 add
names to the list, with no new hooks.

**Ticks.** `UpdateScripts` does one pass over the scripts registered by `BeginUpdate`.
It is also called with phases that run no scripts. Log those too: T02 needs to see
which phases carry `Update`, and what happens when paused.

**Not covered.** The Lua debug console and the developer render script run Lua
by other routes. Both are out of scope.

### Labels for S02

| Label | Records | Args after the tag |
|---|---|---|
| `Register` | call | object type, public function name |
| `Lookup` | as above | as above |

The game does not register object functions with Lua. Each object type hands over a table of names, which
is searched on every `Call`. `Register` logs a whole table the first time a script calls into an object of
that type, with the tag of that script. The managers behind `SysCall` (`ScenarioManager` and others) have similar tables:
all of them are logged at a script's first `SysCall`, with the manager's name as the object type.

### Capture

- Install the hooks before the first script loads. Otherwise tags and
  `Initialise` calls are missed.
- Buffer writes, and flush at least once a second and on exit. A crash then loses little.
- The hook must not raise Lua errors, call script functions or change results.
- Keep captures under about 5 minutes; `tq` loads the whole file.

Captures for T02:

| File | Do |
|---|---|
| `lifecycle-load-<date>.otst` | Load a short scenario, sit still for 30 s, quit to the menu |
| `lifecycle-controls-<date>.otst` | Move one lever by mouse, then one by key; use one control whose script sets another control |
| `lifecycle-pause-<date>.otst` | Run 20 s, pause 20 s, run 20 s; repeat with a frame-rate cap |
| `lifecycle-reload-<date>.otst` | Save, resume the save, then restart the scenario |

### Is a capture usable?

1. `tq files`: status `ok`, not `TRUNC`.
2. `tq files` also counts the scripts: the number matches the scripts expected. To list
   their tags, give `--script` a tag that does not exist (`tq summary <file> --script ?`).
3. `tq summary`: calls = returns for `ScriptTick` and `Update`. A difference in other
   labels means script errors or an unclean exit.
4. `tq args <file> Update --ret`: arg1 is `"ok"` in nearly all records.

### Splitting by script

When header flags bit 0 is set, `tq` reads arg0 as the script tag:

- Gaps (`summary`) and transitions (`order`) are between calls from the same script, on the
  same thread, in the same file.
- `--script <tag>` limits `summary`, `args` and `order` to one script. It takes the
  full tag. Tags restart in every capture, so use it on one file, not a directory.
- `order` ends with the script order within `ScriptTick`: ticks per phase, and the most
  common orders. With `--script`, it gives that script's place in the tick instead.
- Only callbacks run directly by the tick count. A script called by another script's
  callback, `Lookup`, `Register` and `ScriptClose` do not.
- `order` warns about ticks with a missing return, where the order may be incomplete.

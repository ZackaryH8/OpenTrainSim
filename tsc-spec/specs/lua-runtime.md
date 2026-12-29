# Lua runtime

Status: draft (checked in engine scripts; signal and scenario scripts not probed)
Related Lua API: [Call](lua-api/Call.md), [SysCall](lua-api/SysCall.md), [Print](lua-api/Print.md), [Is64Bit](lua-api/Is64Bit.md), [Update](lua-api/Update.md)
Evidence: `tools/probe/` added to the stock Class 166 engine script, captures `physics-gradient-c166-20261219` and `luaapi-register-20261219`. Read with `tq strings <file> ControlExists "S01 "`. Points marked *static* come from static analysis only.

## Purpose
What a script can rely on: the Lua version, its numbers, its libraries, how its file is found,
and what happens when it fails.

## Behaviour
1. **Version**: `_VERSION` is `Lua 5.0.2`.
2. **Numbers are single precision** (32-bit float) when a script runs. `1/3` is 0.3333333432674408,
   and `16777216 + 1 == 16777216` is true. There is no integer type: `7/2` is 3.5 and `4/2` prints as `2`.
   - Compiled scripts still store numbers as 8-byte doubles ([luac-out](formats/luac-out.md)). They
     lose the extra digits when used.
   - An engine using doubles will drift from the original in long sums, such as a clock built by
     adding `Update`'s time step.
3. **One Lua state per script instance.** A global set by one car's script was not visible to the other
   two cars, which run the same file.
4. **Libraries in an engine script**:

   | Library | Present |
   |---|---|
   | base | yes, with `loadstring`, `loadfile`, `dofile`, `require`, `newproxy`, `gcinfo`, `getfenv`, `setfenv` |
   | `string`, `math`, `table`, `coroutine` | yes, as in 5.0: `string.gfind`, `math.mod`, `table.getn`, `table.setn` |
   | `io` | yes, with `popen` |
   | `os` | yes, with `execute` |
   | `loadlib` | yes |
   | `debug` | no |

   A script can thus read files and start programs. The engine should decide what to allow, not copy this blindly.
5. **Added by the game**: the functions `Call`, `SysCall`, `Print`, `Is64Bit`, and the values
   `mEntityAddress` and `mScriptAddress` (userdata, for the game's own use). `Is64Bit()` returns true in the 64-bit game.
6. **File choice**: the blueprint names one script. If both `<name>.out` and `<name>.lua` exist as loose files,
   `.out` is used. The content decides how it is read, not the extension: a `.out` holding plain Lua text works.
7. **`require`** searches `?;?.lua` only. A missing module raises
   ``could not load package `name' from path `?;?.lua'``.
   It runs a file once per Lua state, so once per script instance (rule 3): what has run is kept in the global table
   `_LOADED` (*static*, string at 0x1813A8870), as in stock 5.0. Two crossings that require the same file each get its
   globals.
8. **A script error does not disable the script.** An error raised in `Update` ended that call only. The next
   tick called `Update` again, and it was still being called 100 ticks later. The script stays in the update list.

**Argument order in native functions** (*static*): every API function takes its values from the top of the Lua
stack, the last argument first. So extra arguments are not ignored: they shift the others, and the ones read are the
last ones passed. `Call` and `SysCall` remove only the function name before this.

Each read takes the top value only if it is of the wanted kind: a text read takes a string or a number, a number read
takes a number or a numeric string, neither takes a boolean or nil. A value of the wrong kind stays for the next read,
and the parameter it was tried for keeps its default. So leaving optional arguments out does not leave the others in
place where the kinds differ: `ShowInfoMessageExt(title, message, 10)` reads 10 as the pause flag. Functions whose
arguments are all numbers (`GetNextSpeedLimit`, `GetNextRestrictiveSignal`, `SetEmitterColour`) count how many they
got and take the given ones as the first ones.

| Function | Parameters (text S, number N) | Defaults |
|---|---|---|
| `ShowInfoMessageExt` | S S N N N N | time 10 s, position 16, size 1, pause 0 |
| `ShowAlertMessageExt` | S S N S | time 5 s |
| `ShowMessage` | S S N | type 0 |
| `HighlightControl` | S N N | |
| `PlayVideoMessage` | S N N N S | |

A message with no text read shows `<Invalid arguments to ...>` with the function's name. Readers:
`cScriptState::PopString` 0x180D0D310, `PopFloat` 0x180D0D2A0, `PopInt` 0x180D0D230.

- **No boolean results.** Native functions hand their results back through `cScriptState`'s pushes, which are
  `PushString`, `PushFloat`, `PushInt` and `PushNil` (vtable 0x1812AF9A8, slots `+48`..`+72`); there is no boolean push.
  A yes/no answer is the integer 1 or 0, so a script's `if Call(...) then` is always taken and `~= 0` is the test that
  works. The only `lua_pushboolean` from the game's own code is `cScriptState::Lua_Is64Bit` (0x180D0EB30).

## Timing
The error test: error at 10.005 s, next `Update` at 10.022 s, one tick later.

## Edge cases
- An error skips the rest of that `Update`. Values set before the error keep their new value.

## Open questions
- Is `io` missing in some script types? *Static*: it and `loadlib` are opened only under some condition.
- (Answered, IDA) Script errors are written to the trace log only; an error at the top level means no script is created, an error in `Initialise` keeps the script. See [script-lifecycle.md](script-lifecycle.md), rule 17.
- `.lua` or `.out` inside an `.ap`, against a loose file (F02).

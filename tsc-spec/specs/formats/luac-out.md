# Scripts (`.lua`, `.out`, `.luac`)

Status: draft
Evidence: headers of all 23 loose compiled scripts; shipped `luac.bat`.

| Extension | Content | Where |
|---|---|---|
| `.lua` | plain Lua source | anywhere; text |
| `.out` | compiled Lua | engines, signals, other assets |
| `.luac` | compiled Lua | scenarios (`ScenarioScript.luac`) |

`.out` and `.luac` are the same format: a standard **Lua 5.0** binary chunk, as
written by stock `luac`.

## Header values (identical in all files)

| Property | Value |
|---|---|
| Lua version | 5.0 |
| Byte order | little-endian |
| int, size_t, instruction size | 4 bytes each |
| Instruction fields | opcode 6, A 8, B 9, C 9 bits |
| Number type | 8-byte double (used as single precision when run, see [Lua runtime](../lua-runtime.md)) |

## Behaviour
- Stock Lua 5.0 refuses a chunk whose sizes differ from its own. These chunks use a
  4-byte size_t, so a 64-bit host must accept 32-bit chunks explicitly.
- The shipped batch file compiles with debug information stripped. Some files still
  contain it, including the author's source path.

## Layout (checked by reading 219 compiled scripts, and by running them in `tsc-engine/crates/lua`)

**Header, 14 bytes then the test number**: `1B 4C 75 61` ("\x1bLua"), version `0x50`, endianness `1`, sizes of
int, size_t and instruction (4, 4, 4), field widths 6, 8, 9, 9 (opcode, A, B, C), size of a number (8), then the
8-byte test number 3.14159265358979323846e7. The function body follows.

**Function**: source name (size_t length including the NUL, 0 for none; only the main function has it when
stripped), line defined, `nups`, `numparams`, `is_vararg`, `maxstacksize` (one byte each), line info (count, ints),
local variables (count, name, start pc, end pc), upvalue names, constants (count; type byte 0 nil, 3 number, 4 string),
nested functions (count), code (count, 4-byte instructions). Constants come before nested functions, code last.

**Instruction**: `[A:8][B:9][C:9][OP:6]` from the top bit down. `Bx` is the 18 bits under `A`; `sBx = Bx - 131071`.
Operands B and C of 250 and up name constant `x - 250`.

| Op | Name | Op | Name | Op | Name |
|---|---|---|---|---|---|
| 0 | MOVE | 12 | ADD | 24 | TEST |
| 1 | LOADK | 13 | SUB | 25 | CALL |
| 2 | LOADBOOL | 14 | MUL | 26 | TAILCALL |
| 3 | LOADNIL | 15 | DIV | 27 | RETURN |
| 4 | GETUPVAL | 16 | POW | 28 | FORLOOP |
| 5 | GETGLOBAL | 17 | UNM | 29 | TFORLOOP |
| 6 | GETTABLE | 18 | NOT | 30 | TFORPREP |
| 7 | SETGLOBAL | 19 | CONCAT | 31 | SETLIST |
| 8 | SETUPVAL | 20 | JMP | 32 | SETLISTO |
| 9 | SETTABLE | 21 | EQ | 33 | CLOSE |
| 10 | NEWTABLE | 22 | LT | 34 | CLOSURE |
| 11 | SELF | 23 | LE | | |

- There is no `FORPREP`. A numeric `for` loads initial value, limit and step into `A`, `A+1`, `A+2`, runs
  `SUB A A A+2`, then `JMP` to the `FORLOOP`; the loop variable is `A+3`. `FORLOOP` adds the step, and while the index
  has not passed the limit copies it to `A+3` and jumps back.
- A generic `for` keeps the iterator in `A` and the state in `A+1`; the call that follows asks for `2 + n` values,
  so `A+2` is the control value and the first variable. `TFORPREP` jumps forward to `TFORLOOP`, which calls
  `R(A)(R(A+1), R(A+2))` for `C+1` results into `R(A+2)..`, then runs the `JMP` after it (back to the body) while
  `R(A+2)` is not nil. `TFORPREP` turns a table in `R(A)` into `next, table`, so `for k, v in t do` works.
- `EQ`, `LT`, `LE` and `TEST` are each followed by a `JMP`; the jump is taken when the comparison equals `A`
  (`TEST`: when the truth of `R(B)` equals `C`, which also copies `R(B)` into `R(A)`). That is how `and`/`or` keep values.
- `CLOSURE` is followed by one `MOVE` (capture a local) or `GETUPVAL` (capture an upvalue) per upvalue.
- Nil can be a constant (`SETTABLE` with a nil key value was seen). Booleans cannot.
- Variable arguments: the extra arguments become the table `arg` (with `arg.n`), in the register after the fixed
  parameters (flags in `is_vararg`: 1 has `arg`, 2 is vararg). A function with only flag 1 set still gets the `arg` table: the Class 375
  scripts in the `.ap` archives have `function Debug(self, arg)`-style functions that call `unpack(arg)` with `is_vararg` = 1.

## Open questions
- Which wins when source and compiled files both exist → S01, specs/lua-runtime.md.

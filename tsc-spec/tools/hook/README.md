# Trace hook

Logs what the game's scripts do to a `.otst` file. What it logs, and why:
"Hook writer spec" in `traces/README.md`. Read the output with `tools/tq` only.

## Use

1. Once: `rustup target add x86_64-pc-windows-msvc`. Nothing else is needed.
2. `./install.sh` builds it and copies `version.dll` and `tsc-hook.ini` to the game folder.
3. In Steam, add `WINEDLLOVERRIDES="version=n,b"` before `%command%` in the launch
   options. Keep any other variables already there.
4. Play. Each start of the 64-bit game writes `traces/capture-<date>-<time>.otst` and a
   `.log` with one line: `hooked`, or why not.
5. Rename the capture as listed in `traces/README.md`, then run `tq files` on it.
6. `./install.sh remove` takes it out again. Without the launch option it does nothing.

No `.log` at all means that the DLL was not loaded: check the launch option, and that
`RailWorks64.exe` is the program running.

## Settings (`tsc-hook.ini`)

| Key | Meaning |
|---|---|
| `out` | Folder for captures. Default: the game folder |
| `calls` | Functions to log when scripts call them, separated by commas; `*` = all. Default: `BeginUpdate, EndUpdate, SetControlValue` |

`*` makes large files quickly. A traced call writes two records of about 60-100 bytes.

## How it works

- The script module imports `version.dll`, so the game loads this one first. It
  passes the real functions through, and hooks the script module before any of its code runs.
- It supports one build of `GameManagerVC64.dll` (`src/game.rs`). On any other build it
  changes nothing and says so in the log. After a game update, find the addresses
  again in the IDB and update that file. The DX12 and 32-bit versions are not supported.
- Script functions called through a virtual table are hooked by replacing the table entry;
  the others by a jump at the start of the function.
- A Lua error jumps over all the code between the error and its handler. For that reason
  the wrappers in `src/patch.rs` are assembly, and no Rust code is on the stack while the
  game runs.
- The DLL uses no C runtime and no standard library, so it builds without a Windows SDK.

## Limits

- A string containing a zero byte is cut there.
- A call from a coroutine gets the tag `0:?`.
- `Register` covers entities and their parts, the first time a script calls into one, and the
  managers behind `SysCall`, at a script's first `SysCall`.

## Self-test

`selftest/` runs the game's own script class under the hook, outside the game. It contains
internal layouts, so it is gitignored and exists only on the machine it was written on.

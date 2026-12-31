# tsc-spec — specs and research for a Train Simulator Classic reimplementation

Pick an item from TODO.md; look up only its subsystem in INDEX.md. Don't read `../docs/history/`.

This side produces behaviour specs. The Rust simulator is written in
`../tsc-engine`, from these specs. Engine sessions may also use IDA directly (since 2026-12-19).
(`tools/` is the only code here, and it exists only to capture and analyse traces.)

Specs exist to get Rust written: prefer work that unblocks the engine, and answer
`../tsc-engine/QUESTIONS.md` first. Don't polish a spec that is already usable.

## Spec content rules

- Specs describe behaviour: inputs, outputs, units, formulas, timing, edge cases.
- Give exact IDA references: an "IDA references" section lists function name, address and what is
  there. Addresses are as IDA shows them (image base `0x180000000`) for the build in
  `tools/hook/src/game.rs`; another build moves them. Add field offsets where they save a search.
- Name the function in the IDB first, so that the name and the address both lead to it.
- Point to the code, don't paste it: no decompiled code or pseudocode.
- Public Lua API names (the ones scripters call or implement) are allowed.
- Formulas are written as maths (`F = m·a`), not as code.
- Nothing from the IDB, the binaries or raw traces is committed. Ever.

## Context rules

- Start with one TODO item; carry on into related items while it makes sense.
- Follow the call chain as far as the behaviour needs. Whenever you work out what a function does,
  rename it in the IDB straight away, without asking, even if no spec cites it. Use `Class::Method`
  when the class is known. Only replace `sub_…` names, unless an existing name is clearly wrong, and
  don't name guesses. Comment as you go (names may also be cited in specs and TODO.md).
- Use subagents for broad sweeps. They return tables, not dumps.
- Read traces only through `tools/tq` (summaries). Never cat/hexdump a trace.
- After each item: update the spec and INDEX.md. In TODO.md replace the item with what is left
  (two lines at most), or delete it. No dated log.

## Checking a finding by running it

The `tsc-oracle` MCP server (`tools/oracle/`) runs functions of `GameManagerVC64.dll` under Wine
without the game. Use it to confirm a formula or an edge case read in IDA before writing it down.

## Layout

```
CLAUDE.md          this file
INDEX.md           subsystem table: name, status, spec file, open questions
TODO.md            session-sized tasks + handoffs
specs/<subsys>.md  one file per subsystem (copy specs/_TEMPLATE.md)
specs/lua-api/<Fn>.md  one file per public Lua API function (copy _TEMPLATE.md)
traces/            binary hook logs (*.otst, gitignored); format in traces/README.md
tools/hook/        trace hook for the running game (see its README)
tools/drive/       launches and drives the game remotely (see its README)
tools/oracle/      MCP server that runs the game DLL's functions by IDA address (see its README)
tools/probe/       Lua probe added to a stock train (install.sh, install.sh remove)
tools/tq/          Rust CLI: summaries of traces (counts, arg ranges, call order)
tools/ap-install/  installs AP (InstallShield) pack .exes into RailWorks without a working installer: `ap-install <exe-or-dir>`
```

## tq quick reference

```
cargo build --release --manifest-path tools/tq/Cargo.toml   # binary: tools/tq/target/release/tq
tq files   traces/                 # per-file record counts, duration
tq summary traces/x.otst           # per-hook calls/returns, timing
tq args    traces/x.otst <Hook> [--ret]   # per-arg types, ranges, distinct values
tq order   traces/x.otst [--top N] [--hook <Hook>]   # first-seen order, transitions,
                                                     # script order within a ScriptTick
tq track   traces/x.otst <Hook> [--min X]  # how a value moves over time, one line per movement
tq series  traces/x.otst <Hook[/ARG][:ret][:rate]>... [--every S]  # values side by side over time
tq register traces/x.otst          # which object types offer which functions to which scripts
tq strings traces/x.otst <Hook> <prefix>   # string arguments in full
# summary, args, order, track: add --script <tag> (e.g. 12:Class47_EngineScript) for one script
```

A path may be a file or a directory (all \*.otst inside are aggregated).

## Spec status values

`none` → `stub` → `draft` (behaviour described, gaps listed) →
`verified` (checked against traces) → `frozen` (no further changes expected).

The engine may implement any confirmed behaviour from `draft` onwards. Mark guesses
as guesses in the spec, and list gaps under "Open questions".

## IDA connection

MCP over HTTP: http://127.0.0.1:13337/mcp (IDA must be open; GameManagerVC64.dll).

## Local RailWorks install

- Game dir: `~/.local/share/Steam/steamapps/common/RailWorks` (also reachable via `~/.steam/steam/steamapps/common/RailWorks`)
- Wine path: `S:\steamapps\common\RailWorks` (Proton prefix `~/.local/share/Steam/steamapps/compatdata/24010`, Proton Experimental)
- Run Windows installers with: `STEAM_COMPAT_DATA_PATH=<prefix> STEAM_COMPAT_CLIENT_INSTALL_PATH=~/.local/share/Steam "<Proton - Experimental>/proton" run <exe>`

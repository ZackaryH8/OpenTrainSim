# tsc-engine — Rust reimplementation of Train Simulator Classic

**Your job is to write Rust.** Read TODO.md, pick an item, read its `tasks/<ID>.md` and its spec in
`../tsc-spec/specs/`, then implement and test it. Don't read other tasks, `../docs/history/` or all of QUESTIONS.md.

## Sources

Goal: full compatibility with existing content (trains, routes, scenarios, scripts), and faster than
the original. There is no clean-room split (dropped 2026-12-19). This repo is public: see `../CONTRIBUTING.md`.

- Start from `../tsc-spec/specs/`; its "IDA references" tables say where to look. If a spec is missing something or unclear, look in IDA directly
  (connection: `../tsc-spec/CLAUDE.md`) instead of guessing.
- Reimplement, don't copy: understand what the original does, then write your own design in idiomatic
  Rust. Don't translate decompiled functions line by line or paste them into code or comments.
- When IDA or a capture answers something, add it to the spec too, so it is only looked up once.
- Whenever you work out what a function in IDA does, rename it there straight away, without asking,
  even if no spec cites it. Use `Class::Method` when the class is known. Only replace `sub_…` names,
  unless an existing name is clearly wrong, and don't name guesses.
- A trace of the running game beats a reading of the code when they disagree.
- Read traces only through `../tsc-spec/tools/tq`.
- Public Lua API names must match exactly. Choose your own names for everything else.
- Never commit game files, binaries, the IDB, decompiled output or raw traces.

## Working rules

- Any confirmed behaviour in a `draft` or later spec can be implemented now.
- DIFFERENCES.md lists where we differ from the original on purpose. It overrides the specs.
- **Never implement anything from ENHANCEMENTS.md**, not even groundwork for it. It only holds ideas; the
  owner has to name one before any work on it starts.
- If neither the spec nor a short look in IDA settles it, make a reasonable assumption, mark it
  `// ASSUMPTION(Qnn): ...` matching an entry in QUESTIONS.md, and carry on.
- Carry on into the next TODO item while it makes sense.
- One crate per subsystem under `crates/`. Add crates when there is code for them.
- Keep files under about 500 lines: past that, split the parts into child files. `foo.rs` holds the
  types and main flow, `foo/` beside it holds the parts. Never create a `mod.rs`.
- Follow current Rust: the latest stable release and edition, and the Rust Style Guide and API
  Guidelines. Don't use an older form where the language now has a newer one.
  Exception: `menu-ui` stays on the toolchain in its `rust-toolchain.toml`, because Ruffle doesn't
  build on anything newer. The crates it uses (`assets`, `world`, `serz` and what they depend on)
  must still build with that version.
  Start each file with a `//!` line, and give public items a `///` line.
- Parsers return errors on bad input; they never panic.
- Test against the values and edge cases in the spec, using hand-made data.

## Before stopping

1. `cargo fmt`, `cargo clippy --workspace --all-targets` and `cargo test --workspace` are clean.
2. Update `tasks/<ID>.md`: rewrite it to the current state and what is next (no dated log; under 30 lines).
   Finished item: delete its file and TODO.md line, add the ID to "Finished". TODO.md stays one line per item.
3. Add new unknowns to QUESTIONS.md.

## Game install

Train Simulator Classic (Steam): `~/.local/share/Steam/steamapps/common/RailWorks`
(also reachable as `~/.steam/steam/steamapps/common/RailWorks`). Routes are in `Content/Routes/`.
Don't search the whole disk for it.

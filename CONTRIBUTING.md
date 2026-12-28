# Contributing

## Reporting problems

- **Something wrong in one train, route or scenario:** report it in
  [OpenTrainSim-compat](https://github.com/ZackaryH8/OpenTrainSim-compat), whatever the cause. It has one
  issue per add-on.
- **A fault in the engine itself:** open an issue here. Link the add-on reports it explains.
- **A question, or not sure where it belongs:** ask on [Discord](https://discord.gg/9tQWc7UnmR).

## Pick something

Open items are in [tsc-engine/TODO.md](tsc-engine/TODO.md) (code) and
[tsc-spec/TODO.md](tsc-spec/TODO.md) (research). Notes for an engine item are in
`tsc-engine/tasks/<ID>.md`. Unknowns are in [tsc-engine/QUESTIONS.md](tsc-engine/QUESTIONS.md).
Open an issue before starting something large.

The working rules in [tsc-engine/CLAUDE.md](tsc-engine/CLAUDE.md) and
[tsc-spec/CLAUDE.md](tsc-spec/CLAUDE.md) apply to people as well as AI assistants. You do not need
IDA or an AI assistant: the specs are enough for most engine work.

## Before opening a pull request

In `tsc-engine/`:

```bash
cargo fmt --all
cargo clippy --workspace --all-targets
cargo test --workspace
```

Tests that need the game are ignored by default. If you have it, set `RAILWORKS_DIR` and run
`cargo test --workspace -- --ignored`. Some of them need particular add-on packs.

Say in the pull request what you tested, and whether you tried it against the game.

## Using an AI assistant

You can use AI to write code, specs or docs here. But if it goes tits up, that is on you, not the AI:
you are responsible for everything in your pull request, as if you had typed it yourself.

- Read the whole diff and make sure you can explain it.
- Run the checks above.
- Say in the description that an assistant helped, and with what.
- If it breaks something, you are the one who fixes it.

The working rules above apply to assistants too. Pull requests that are unread, untested, or far
bigger than what they claim to do will be closed without a review. Keep them small: one item or one
fix each.

## How to lay out code

- One system per file. A file past about 500 lines should be split: `foo.rs` for the types and main
  flow, and one child file per part in `foo/` beside it. Don't create `mod.rs` files.
- Start every file with a `//!` line saying what it is for, and give public items a `///` line that
  says what they do or why, not what their name already says.
- Comment where the original game's behaviour is not obvious, with the spec or capture it comes from.

## Never include

- Game or add-on files (models, textures, sounds, blueprints, `.ap`, `.exe`, `.dll`), or keys taken
  from them: the engine reads those from the player's own copy when it runs
- Decompiled code or pseudocode, IDA databases, or raw traces
- Code translated line by line from the original: write your own design from the described behaviour

## Licence

By submitting a contribution you agree that it is your own work, and that it is licensed under
[LICENSE.md](LICENSE.md).

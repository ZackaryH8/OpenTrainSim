# tsc-engine

The simulator. One Rust crate per subsystem under `crates/`; the viewer is the program.

| Crate | What it does |
|---|---|
| `serz` | Reads and writes SERZ files (the game's binary format) and their XML form |
| `lua` | A Lua 5.0.2 interpreter in safe Rust, as the game's scripts need it |
| `assets` | Finds and loads models, cross-sections and textures from the game's `Assets` folder |
| `world` | Loads routes, scenarios and blueprints; the track graph and followers |
| `controls` | The named levers, buttons and gauges of a vehicle |
| `physics` | Traction, resistance, gradient and brakes of a consist |
| `animation` | Which animations of a model are at what time |
| `atmosphere` | The sky of the newer weathers: sun, moon, stars, the light they give, and the shapes of clouds |
| `environment` | The sky, light and weather at a time of day |
| `script` | Runs the game's Lua scripts and answers their API calls |
| `signalling` | Signal scripts, and the walk along the track between them |
| `sound` | Samples, sound control files, and the mixer |
| `gpu-memory` | Asks the GPU's driver how much memory there is and how much is used; the only crate with unsafe code |
| `render` | Draws models and ground with `wgpu`; knows nothing about the simulation |
| `viewer` | The program: window, input, cameras, HUD, and the drive that ties the rest together |

A crate only depends on crates above it in this table, and `viewer` uses most of them. Behaviour
comes from [../tsc-spec/specs/](../tsc-spec/specs/); open items are in [TODO.md](TODO.md); where the
engine differs from the original on purpose is in [DIFFERENCES.md](DIFFERENCES.md).

## Running it

The program needs an installed copy of Train Simulator Classic. It finds it through Steam
(registry and library list); if it cannot, it asks on the first launch, and the folder can be
changed later under Settings. `RAILWORKS_DIR` overrides both.

A Windows build can be made on Linux with `cargo xwin build --release -p viewer
--target x86_64-pc-windows-msvc` (`cargo install cargo-xwin`).

## How the code is laid out

- A file starts with a `//!` line saying what it is for. Read that, then the item names.
- A module that grew past a few hundred lines is split: `foo.rs` holds the types and the main
  flow, and each child file in `foo/` holds one part (`route/ahead.rs`, `drive/brakes.rs`, ...),
  with its own `//!` line. Tests live in `foo/tests.rs`.
- Specs say what the original does; the code says how this engine does it. Neither copies the other.

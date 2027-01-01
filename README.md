<img src="docs/images/logo.svg" alt="OTS logo" width="96">

# OpenTrainSim

A Rust reimplementation of the simulator in Train Simulator Classic, aiming to run existing content
(trains, routes, scenarios and scripts) faster than the original. Early and incomplete.

**You need your own installed copy of Train Simulator Classic.** No game files are included. This
project is not affiliated with or endorsed by Dovetail Games or any add-on publisher.

![Driving from the cab, waiting at a station platform](docs/images/cab.png)

![The menu: pick a route, a start and a train](docs/images/menu.png)

The routes and trains in these pictures are separately installed game and add-on content, and are not included.

Website: [opentrainsim.co.uk](https://opentrainsim.co.uk) · Questions and chat: [Discord](https://discord.gg/9tQWc7UnmR)

## Download

Get the newest build for Windows, Linux or macOS from
[Releases](https://github.com/ZackaryH8/OpenTrainSim/releases/latest). Builds are numbered, not
versioned. When there is a newer one, an update button appears at the top of the menu.

- **Windows:** unzip and run `OpenTrainSim.exe`. It is not signed, so SmartScreen may ask: choose
  *More info*, then *Run anyway*.
- **Linux:** unpack and run `./OpenTrainSim`.
- **macOS:** unzip, then in a terminal run `xattr -d com.apple.quarantine OpenTrainSim` once, as it
  is not signed. Train Simulator Classic has no macOS version, so choose a copy of its `RailWorks`
  folder. Not yet tried on a Mac.

Sound has not yet been tried on Windows or macOS.

## Build it

With a recent stable [Rust](https://rustup.rs) toolchain (developed on Linux):

```bash
cd tsc-engine
export RAILWORKS_DIR="$HOME/.local/share/Steam/steamapps/common/RailWorks"
cargo run --release -p viewer -- "$RAILWORKS_DIR/Content/Routes/00000001-0000-0000-0000-000000000000"
```

See [VIEWING.md](VIEWING.md) for driving, controls and options.

## Layout

| Folder | What is in it |
|---|---|
| [tsc-engine/](tsc-engine/) | The engine: one Rust crate per subsystem, open items in [TODO.md](tsc-engine/TODO.md) |
| [tsc-spec/](tsc-spec/) | Behaviour and file-format specs, open items in [TODO.md](tsc-spec/TODO.md), and capture tools |
| [website/](website/) | The project's website |

## Contributing

Pull requests are welcome: see [CONTRIBUTING.md](CONTRIBUTING.md). You can use AI tools, but you
are responsible for what you submit, including when it goes wrong.

## Licence

[OpenTrainSim Noncommercial Share-Source License 1.0](LICENSE.md). In short: free to use, change and
share for noncommercial purposes; no selling and no paid access; anything you distribute or run for
others must have its source public under the same terms. The licence text is what counts, not this
summary. The bundled Liberation Sans font has its [own licence](tsc-engine/crates/render/fonts/LICENSE), and so has the
[sky data](tsc-engine/crates/atmosphere/src/hosek/xyz.txt) of Hosek and Wilkie.

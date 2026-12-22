# menu-ui: the game's own menus (proof of concept)

Runs the original front-end movies (`data/scaleform/*.swf`) in the [Ruffle](https://ruffle.rs) Flash
player, answers their calls from the installed routes and trains, and starts the viewer with what
was picked. Behaviour is in `../../tsc-spec/specs/menus.md`.

## Run

```sh
cargo build --release -p viewer      # in tsc-engine/
cd menu-ui
./setup.sh                           # once: fetches Ruffle into ../../vendor and patches it
cargo run --release                  # or: cargo run --release -- /path/to/RailWorks
```

Needs Rust 1.100 (`rust-toolchain.toml` asks rustup for it), Java (Ruffle's build) and Vulkan.
`MENU_TRACE=1` prints every call the movie makes; unanswered names are printed once anyway.

## State (2026-12-21)

Seen working, from screenshots of the program:
- The home screen: artwork, fonts, buttons with labels.
- **Drive** opens the drive screen (it lands on the Career tab, which is empty).
- The viewer's `--clock HH:MM`, which this program passes, starts at that time.

Not working or not tried:
- **Quick Drive tab**: a scripted click on it did not switch the tab in the last test. The movie did
  run some quick drive calls (selection getters, `GetConsistInfo`, `GetRouteAssets`).
  This is the next thing to find out: try it by hand first.
- So route, train, start and time selection, **Start**, and the launch of the viewer from the menu
  are written but have never run end to end.
- Season and weather are remembered but not passed to the viewer.
- The Career tab's title shows as "T"; a few labels stay as `$Key` words or are only the key.
- Career, Standard, Free Roam, Profile, Build, Academy, Store: not answered.
- Keyboard input is not passed to the movie (so no search box).
- Frames are read back from the GPU and copied to the window on the CPU: simple, not fast.

## How it works

| File | What it does |
|---|---|
| `src/main.rs` | Window, mouse, fonts from `fonts_en.swf`, Ruffle player, starting the viewer. |
| `src/game.rs` | The calls the movie makes. Borrows the viewer's `fleet.rs` for the list of trains. |
| `ruffle.patch` | Our changes to Ruffle at `687ebdff`. |

It is a separate Cargo workspace because Ruffle needs a newer compiler and an older `wgpu` than the
engine. Ruffle lives in `../../vendor/` because Cargo cannot load it from inside another workspace.

The patch does four things:
1. `Player::invoke_root`: call a method of the movie's root (the game's `root.Name` calls).
2. Sets `scaleform.gfx.Extensions.isGFxPlayer`. Without it the movies think they are not in the game
   and show built-in dummy data without calling anything.
3. Shows `$SOME_KEY` text as words, standing in for Scaleform's translator.
4. Nothing else; the debug overflow checks Ruffle trips on are turned off in `Cargo.toml`.

After changing Ruffle: `git -C ../../vendor/ruffle diff > ruffle.patch`.

## Reading the movies

The data each call must return was read from the ActionScript, decompiled with
[JPEXS ffdec](https://github.com/jindrapetrik/jpexs-decompiler) (26.6.0 used):
`java -jar ffdec.jar -export script OUTDIR movie.swf`. Keep the output out of the repository.
The classes that matter: `QuickDriveManager`, `QuickDriveTabData`, `ProductInfoManager`,
`DrivingTabFrame`, `MenuSystemMaster`, `Engine`.

## Next
1. Get the Quick Drive tab to open, then walk loco, route, start, time, Start.
2. Decode `Languages/en.lan` for the real strings.
3. Pass season and weather to the viewer.
4. Decide whether the menus belong in the viewer's window (needs matching `wgpu` versions).

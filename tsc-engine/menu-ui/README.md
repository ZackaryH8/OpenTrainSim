# menu-ui: the game's own menus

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

Test without a window: `MENU_SCRIPT="wait 4; click 149 590; wait 4; shot drive.png"`. Clicks are in
movie pixels (1280 × 720); a started drive is printed, not run.

Steps: `wait SECONDS`, `click X Y`, `type WORD`, `shot FILE.png`, `times` (prints how long frames
took). Set `XDG_CONFIG_HOME` to a scratch folder so that a test does not change your own settings.
`MENU_FPS=1` prints the window's frames per second and longest gap each second.

## State (2026-12-26)

Seen working, from screenshots of the program:
- Drive: Quick Drive with season, weather, time and Random; Career, Standard and Free Roam with
  real scenarios, pictures, difficulty, medals, search, favourites and filters.
- The consist editor (Quick Drive, the train, Custom): every installed vehicle with its weight and
  length, 3D pictures drawn by the viewer, coupling checks, saving. Trains are saved in our own
  config folder, never in the game's.
- Academy: every installed tutorial, by type and engine.
- Profile: your record as the game and Steam saved it, and what is installed. It is only read.
- Build: the Route and Scenario lists.
- Settings: values start from the game's profile. Full screen, antialiasing, field of view, volume,
  ambient volume and "exit on SPAD" are shared with the viewer; the others are only kept.
- Ours: an Extras tile with a page of its own (random drive, looks, viewer settings) and a dark
  theme for every screen.

Not working:
- Steam's part: the Workshop tab always says "No results found"; Store and DTG Live stay greyed;
  achievement pictures are plain squares. Nothing here can buy, download or publish.
- The route and scenario editors, and Build's delete, clone, rename and new.
- Our drives are not added to the record; no resume or debrief.
- Steam engines can be in a consist but not drive it.
- In the dark theme the clock's hands are dark.

Not tried: returning to the menu after a drive, opening a web page or folder for real, and hearing
the volume settings.

## How it works

| File | What it does |
|---|---|
| `src/main.rs` | Finds the game and starts the window or a script. |
| `src/window.rs` | The window, mouse and keys, starting the viewer. |
| `src/menu.rs` | The Ruffle player: fonts, calls both ways, our page. |
| `src/script.rs` | `MENU_SCRIPT`: clicks and screenshots without a window. |
| `src/game/` | The calls the movies make, a module for each screen. Borrows the viewer's `fleet.rs`. |
| `src/game/options.rs`, `memory.rs` | Settings and what is remembered, in `~/.config/opentrainsim/`. |
| `src/game/consists.rs`, `previews.rs` | The consist editor and its pictures. |
| `src/game/extras.rs`, `pages/` | Our tile and page. `pages/build.sh` compiles the ActionScript. |
| `ruffle.patch` | Our changes to Ruffle at `687ebdff`. |

It is a separate Cargo workspace because Ruffle needs a newer compiler and an older `wgpu` than the
engine. Ruffle lives in `../../vendor/` because Cargo cannot load it from inside another workspace.

What the patch does:
- `Player::invoke_root`: call a method of the movie's root (the game's `root.Name` calls).
- `Player::add_script`: run a compiled script of ours in the movie.
- Sets `scaleform.gfx.Extensions.isGFxPlayer`. Without it the movies think they are not in the game
  and show built-in dummy data without calling anything.
- Translates `$SOME_KEY` text with the strings the program gives it (`set_translations`).
- Draws `scale9Grid` (`display_object/nine_slice.rs`), which Ruffle reads but ignores; without it
  frames and buttons are stretched and lose their borders.
- Builds the children a goto places before the goto returns, as Flash does. Without this,
  tab titles stay at their placeholder "T".
- The dark theme (`display_object/theme.rs`, `set_dark_theme`): recolours the movies' own shapes,
  pictures and text as they are drawn. Loaded photos and signal colours stay as they are.
- `set_picture` (`bitmap/pictures.rs`): shows the program's pixels in place of a named picture, as
  Scaleform's render targets do.

After changing Ruffle: `git -C ../../vendor/ruffle diff > ruffle.patch` (`git add -N` new files
first). `setup.sh` leaves an existing clone alone: delete it to get a newer patch.

## Reading the movies

The data each call must return was read from the ActionScript, decompiled with
[JPEXS ffdec](https://github.com/jindrapetrik/jpexs-decompiler) (26.6.0 used):
`java -jar ffdec.jar -export script OUTDIR movie.swf`. Keep the output out of the repository.
The classes that matter: `QuickDriveManager`, `QuickDriveTabData`, `ProductInfoManager`,
`DrivingTabFrame`, `MenuSystemMaster`, `Engine`.

## Next

See `../tasks/E43.md`.

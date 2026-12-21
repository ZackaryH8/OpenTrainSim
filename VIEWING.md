# Viewing trains and routes

The `viewer` crate in `tsc-engine` shows either a single 3D model (a train, wagon, building…) or a whole route, with a free-fly camera.

## Run it

From `tsc-engine/`:

```bash
cargo run --release -p viewer -- <THING> [options]
```

Use `--release`; debug builds are slow on big routes.

`<THING>` is either:

| To see | Give it | Example |
|---|---|---|
| A train / vehicle / any model | path to a `.GeoPcDx` file | `.../Assets/DTG/Class91Pack02/...GeoPcDx` |
| A route | path to the route folder | `.../Content/Routes/00000001-0000-0000-0000-000000000000` |

Game install: `~/.local/share/Steam/steamapps/common/RailWorks`

## Examples

```bash
RW=~/.local/share/Steam/steamapps/common/RailWorks

# A route (use 00000001-… — it has working assets; see notes below)
cargo run --release -p viewer -- $RW/Content/Routes/00000001-0000-0000-0000-000000000000

# A route, 8 km view distance, starting at a chosen spot
cargo run --release -p viewer -- $RW/Content/Routes/00000001-0000-0000-0000-000000000000 --distance 8 --camera 0,20,0,90,-10

# A model (find one under $RW/Assets/<Provider>/<Pack>/...)
cargo run --release -p viewer -- "$RW/Assets/DTG/SomePack/RailVehicles/Diesel/Thing/Engine/Thing.GeoPcDx"

# Save a PNG instead of opening a window
cargo run --release -p viewer -- <THING> --screenshot out.png
```

Find vehicle models with (scoped to the Assets folder, not the whole disk):

```bash
find $RW/Assets/DTG -iname '*.GeoPcDx' | grep -i RailVehicles | head
```

## Driving a train from a menu

Open a route with no `--loco`: a menu appears. Up/Down choose, Enter goes on, Backspace goes back. Pick a scenario, a start (spawn point),
then a ready-made train from any installed pack (steam is left out). The train stands at the start; drive with the keys listed under
Controls. M opens the menu again. To skip it:

```bash
cargo run --release -p viewer -- $RW/Content/Routes/00000001-0000-0000-0000-000000000000 \
  --consist $RW/Assets/DTG/Class375Pack01/PreLoad/Cl375_SEGrey3rd_9.bin --scenario 2ab306d7 --spawn 0
```

## The HUD

A driven train has the game's HUD, drawn with the pictures in your install. **F4** shows or hides the full
HUD, **F3** the minimal one, and **F5** (with the HUD off) a debug panel. `--hud full|minimal|off` picks the
one to start with. Its buttons and levers cannot be clicked yet; drive with the keys.

## Options

| Option | Meaning |
|---|---|
| `--camera X,Y,Z,YAW,PITCH` | Start position (metres) and look direction (degrees). On a route, Y is height above ground. |
| `--distance KM` | How far to draw on a route (default 4, max 30). |
| `--hide NODE[,NODE...]` | Hide named nodes of a model, and everything attached to them. |
| `--anim FILE.ban[@SECONDS]` | Pose a model as this animation is SECONDS in (default 0); repeat for several. |
| `--set CONTROL=VALUE` | Set a vehicle control before the first frame (e.g. `DoorsOpenCloseLeft=1`); repeat for several. |
| `--time SECONDS` | Start animated textures this far in. |
| `--screenshot FILE.png` | Render one picture and exit (no window). |
| `-h`, `--help` | Show usage. |

## Controls

- **Mouse**: hold any button and move to look around
- **W A S D**: fly
- **E / Q**: up / down
- **Shift**: faster
- **Esc**: quit

## Notes

- Test scenery on route `00000001-0000-0000-0000-000000000000`. Liverpool–Manchester has no assets, and ECML models come out scrambled.
- Prefer diesel/electric vehicles; steam locos aren't supported yet.
- `--train MODEL.GeoPcDx --speed M/S` runs a model along the track at a fixed speed.
- **Driving (E09):** add `--loco VEHICLE.bin`, the vehicle's blueprint (electric and diesel-electric engines). Mass, resistance and the engine curve come from it. The levers come from the vehicle's own blueprint (`controls` crate): you drive at Expert, and the keys come from the vehicle's own input mapper (its `ExpertRemapper`, found in an `InputMappers` folder beside the vehicle or in `Kuju/RailSimulatorCore`), as in the game: for example A/D move the throttle and brake, W/S the reverser, `,` / `.` the dynamic brake, Backspace the emergency brake; the start-up prints which mapper it loaded. The keys drive only while the camera is chasing (`C`) or in the cab (`V`); in the free camera WASD fly it. `C` follows the train (hold a mouse button to turn round it, wheel to zoom the lens, arrows to move nearer, further and round, Shift for faster; Control with Up / Down tilts and with Left / Right looks at the next vehicle), `V` looks from the driver's seat (`--cab` starts there; hold the right mouse button to turn your head within what the cab allows; point at a lever or switch to see its name, left-click buttons and switches, left-drag levers; the position comes from the vehicle's cab camera blueprint). The window title shows mph, throttle and effort. `--throttle 1 --time 30 --screenshot out.png` runs 30 s headless and prints the same line. Example (scrambled add-on models load: the pack key is found from the file's path):
  ```bash
  RW=~/.local/share/Steam/steamapps/common/RailWorks
  V=$RW/Assets/DTG/Class375Pack01/RailVehicles/Electric/Class375
  cargo run --release -p viewer -- $RW/Content/Routes/00000001-0000-0000-0000-000000000000 \
    --train $V/SE-Grey/375_DMOC.GeoPcDx \
    --loco $V/SE-Grey/Class375_DMOC.bin
  ```
- **Control panel:** the window also serves a page at <http://localhost:8787/> (`--panel PORT` to move it, `--panel 0` to turn it off; local machine only). It shows speed, effort, acceleration, frame rate and camera position live, and has a throttle slider, reverser, follow-train toggle and a go-to-camera box. The page is `tsc-engine/crates/viewer/src/panel.html`, plain HTML with no build step.
- `cargo run -p world --example dump -- FILE` prints any SERZ file (`.bin` or XML) as a tree, for finding field names.
- Run `cargo run -p viewer -- --help` for the current option list; it's the source of truth (`tsc-engine/crates/viewer/src/args.rs`).

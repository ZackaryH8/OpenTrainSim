# Deliberate differences from the original

Places where the engine behaves differently from Train Simulator Classic on purpose. The specs
describe the original and stay as they are. Add an entry only when the user has agreed to it.

## D01 A stopped train stays still

Agreed: 2026-12-18. Status: implemented in `physics::Consist` (speed set to 0 under 0.05 m/s when friction holds; see Q11).

- **Original:** a stopped train keeps creeping at about 0.001 m/s, brakes on or off, and the
  movement is visible from the free camera. See "Edge cases" in `../tsc-spec/specs/physics.md`.
- **Engine:** when a train is nearly still and its brakes or friction can hold it against every
  other force, set its speed to exactly 0. It stays at 0 until the forces exceed what can hold it.
- **Must still move:** a train on a slope too steep for its brakes and friction, and a train
  starting under light power.
- **Risk:** scripts written for the original never see a speed of exactly 0 once the train has
  run. A test for `speed == 0` can now pass, and a division by speed can now fail. Check the
  installed scripts for both before implementing. If any depend on the creep, report a tiny speed
  to scripts and keep the train itself still.
- **Open:** the speed that counts as "nearly still".

## Sound
- **Software mixer**, not OpenAL (no development files on the build machine). Distance gain, Doppler
  (factor 0.75, 343.2 m/s) and the roll-offs follow OpenAL's formulas.
- **Panning:** done by our mixer with the gains of the game's own OpenAL Soft 1.20.1 on stereo output
  without HRTF (sound.md, "Output"); the original leaves it to the device, so a player with HRTF or
  surround hears it differently.
- **Voice limit:** 64 by default and configurable; the original has as many as the device gives (up to 256).
- **Loop points** count frames; the original scales by bytes per sample (the same for mono).
- **RIFF chunks** are padded to even sizes; the original does not pad.
- **Missing controller** in a modifier is skipped; the original reads an uninitialised value.

## D02 SilverLining weather without the SilverLining library

Agreed: 2026-12-21 (task E42). Status: implemented in `crates/environment`.

- **Original:** with a SilverLining weather the sun, moon and ambient colours and the sun's and
  moon's directions come from the library's atmosphere model, which also draws the sky and clouds.
- **Engine:** the sky blueprint's colours and directions, with cloud darkening `c` = 0.5, and the
  sky blueprint's fog. The library's model is not to be reversed.

## D03 Own front end and HUD

Asked for by the user: 2026-12-21. Status: implemented in `crates/viewer/src/ui` and `dash.rs`.

- **Original:** Flash menus run by Scaleform (menus.md) and a HUD of the game's `.dlg` pictures.
- **Engine:** our own screens, drawn with `render::Overlay`: one setup screen (route, start, train, time,
  season), pause, settings, controls, and a HUD bar. The original's HUD pictures stay as "HUD style:
  Classic". `menu-ui` (the game's Flash menus in Ruffle) is untouched.

## Track drawing

- **Junctions** are built from the shapes of the lines, not per pattern: wherever centre lines are
  within 2.7 m, rails are cut where they cross, with check rails opposite, and timbers span the
  lines.
- **Switch blades** are the rail of each exit that runs inside another exit's gauge, from the toe until
  it is 0.14 m clear (at most 25 m). Each is a straight hinge at its heel, opens 0.11 m at the tip and
  is planed over its last 3 m. A move takes the time the track rules give.
- **G and Shift+G** throw the next points within 2 km ahead of or behind the train; points under it
  stay. Nothing else is checked (no signals, no interlocking).
- **Levels of detail** of swept sections are chosen for squares of 256 m, never less detailed than at
  the section's own distances.

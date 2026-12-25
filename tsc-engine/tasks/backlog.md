# Backlog

- Junctions: traverser / turntable / road pattern entry lists not decoded; scenario `JunctionSave` not applied (match node by
  position); no Lua / dispatcher `setState` caller; no run over a real junction on route `00000001…`
- Junction rails 1:1: turnouts, crossings, 3-ways and slips lay the original's pieces. Blades of 3-ways are not drawn and
  slip blades are still the shape-based ones. Not compared with the running game (Q103, Q104). Rails look blue in the
  viewer: not found yet (rail material is plain `LoftTexDiff`, no reflection).
- Track drawing: third rail runs through junctions unchanged; blade shape and movement (Q81) and the rest not yet
  compared with the running game; no point levers or motors beside the track
- Bogies: route cant (roll is 0)
- Cameras (camera-input.md): joystick cycle, cinematic / derailment / untethered, extra cab viewpoints, head sway, scenery lift of the outside camera, `SwitchToNextFrontCab`, script `ActivateCamera`; passenger view sound
- Animation: coupling animations, flipped-car wheel direction, look at animated scenery and cab clips
- Trains: coupling, `MaximumConsistLength` / power filtering (Q24), destinations, `ValidBuildAndDriveRoutes`
- Diesel: start-up, field diverts; the geared model (Class 166) has assumed shift thresholds and gear units, and the flat unit power ignores the RPM curve (Q17, Q31)
- Controls: linked levers (rule 12)
- Rendering: characters in rest pose, no rain on cab glass
- Models: single-file `viewer/src/loader.rs` doesn't use pack keys; `cross_section::tests::details_follow_each_other` fails
- Lua VM: no stack traces or variable names in errors (coroutine limits: Q22)
- Cab view: a driven car with no cab (Class 180 `MSL`) silently gets the outside camera; say so, or look from the nearest cab car
- Cab mouse pick: doesn't read `NONCOLLIDABLE` materials / `StartNoncollidable` (materials and named objects) or a
  `cHcSGCollisionNode` collision mesh, which replaces the drawn one. No installed loose-file cab has either (`.ap` cabs
  not checked). `../tsc-spec/specs/cab-input.md` rule 3
- Environment (`environment.md`): no sky dome, clouds, rain or snow drawing, lightning or location events; the
  background is the horizon colour. `AmbientLevel` / `ContrastLevel` not read from the player profile. Scripts see
  12:00 in `Initialise`. Only the Deferred Mode light (not the back fill and up light of rule 8). Weather extension blueprints: none installed loose, parser untried on a real one
- Lights (`lights.md`): matches the original's falloff, half-angles, night flag, glare, specular and `AnimTexture` (IDA-confirmed). Missing: projected textures (`ProjectedTexture`, scenery
  `ProjectedLight`), shadows, lens-flare ghosts hidden by scenery, the lights of road vehicles and of cars not in the driven
  train's scripts' reach (they stay off until a script activates them), a cap of 256 lamps per frame (the original has none)
- Per-object values saved in scenery tiles beyond position, child matrices and lights: render `DetailLevel` / `Global`,
  water and decal sizes, `Palette0..2Index` (18 IDA field tables have `Saved`, most render ones; string 0x18121BAB4), one
  unidentified table with `Colour`/`Width`/`Height`/`Fade…Percent` (`Saved` at +0x54, entry 0x18164FC70). Check another route for palettes
- Ground levels (render `levels.rs`, `ground.wgsl`): the route's baked distant pictures (`Terrain/textures/tile_XX_YY`, atlas of
  8 × 8 blocks of 8192 m; spec terrain.md "Distant terrain texture") and `DistantPatches` meshes are not read, because no installed
  route has them to test with; beyond 1.45 km the ground fades to `DistantTerrainColour`. The quality options (512-texel levels, 2 detail levels) are not offered;
  forward-lit `ModT1Detail` (detail added after lighting) is not used. Look at the ballast and grass close up by hand.
- Route map (`../tsc-spec/specs/route-map.md`): not drawn, because the engine has none yet: other trains, dispatcher
  search paths and reversing points. No joystick axes or pad shortcuts. Arial and Verdana are the built-in Liberation Sans. Momentum after a drag
  assumes 60 frames a second (the original's depends on the frame rate). Not yet compared with the running game

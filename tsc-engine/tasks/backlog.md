# Backlog

- Junctions: traverser / turntable / road pattern entry lists not decoded;
  no run over a real junction on route `00000001…`
- Junction rails 1:1: turnouts, crossings, 3-ways and slips lay the original's pieces and blades. Blades,
  3-ways and slips not compared with a picture from the running game (double slip 261 is just north of the Oxford start; see
  `tsc-spec/tools/drive/README.md`). Rails look blue in the
  viewer: not found yet (rail material is plain `LoftTexDiff`, no reflection).
- Track drawing: third rail runs through junctions unchanged; not yet
  compared with the running game; no point levers or motors beside the track
- Animation: coupling animations, look at animated scenery and cab clips
- Cameras (camera-input.md): joystick cycle, cinematic / derailment / untethered, extra cab viewpoints, scenery lift of the outside camera, `SwitchToNextFrontCab`, script `ActivateCamera`
- Trains: `MaximumConsistLength` / power filtering (Q24), destinations, `ValidBuildAndDriveRoutes`
- Diesel: start-up, field diverts; the geared model (Class 166) has assumed shift thresholds and gear units, and the flat unit power ignores the RPM curve (Q17, Q31)
- Controls: linked levers (rule 12)
- Rendering: no rain on cab glass
- Named shaders (`dev/StandardShaders.shaders`): blended older materials follow their texture stages; solid ones are
  still drawn by name, where the game replaces them by vertex format (shaders.md "Replacement"). Generated
  coordinates and first-pass blending answered (Q110), see the named-shaders item below. Not compared with the running game
- Cab mouse pick: doesn't read a `cHcSGCollisionNode` collision mesh, which replaces the drawn one. `CollisionRoot` holds
  no node in any of the 153861 readable installed models, loose or in `.ap` (6 unreadable), so what a filled one looks
  like is unknown. Clicks also reach models added right on the vehicle, which the game never tests (made for `tasks/E48.md`).
  `../tsc-spec/specs/cab-input.md` rule 3
- Passenger view: children of children that are only seen from inside are not drawn (`text_geometry`); the cab has them
- Environment (`environment.md`): no rain or snow drawing, lightning or location events. The
  cloud layers' turn is not saved. Only the Deferred
  Mode light (not the back fill and up light of rule 8). Weather extension blueprints: none installed loose, parser untried
  on a real one
- Lights (`lights.md`): matches the original's falloff, half-angles, night flag, glare, specular and `AnimTexture` (IDA-confirmed). Missing: projected textures (`ProjectedTexture`, scenery
  `ProjectedLight`), shadows, graphics option 37 (glare on or off), the lights of road vehicles and of cars not in the driven
  train's scripts' reach (they stay off until a script activates them), a cap of 256 lamps per frame (the original has none)
- Per-object values saved in scenery tiles beyond position, child matrices and lights: render `DetailLevel` / `Global`,
  water and decal sizes, `Palette0..2Index` (18 IDA field tables have `Saved`, most render ones; string 0x18121BAB4), one
  unidentified table with `Colour`/`Width`/`Height`/`Fade…Percent` (`Saved` at +0x54, entry 0x18164FC70). Check another route for palettes
- Ground levels (render `levels.rs`, `ground.wgsl`): the route's baked distant pictures (`Terrain/textures/tile_XX_YY`, atlas of
  8 × 8 blocks of 8192 m; spec terrain.md "Distant terrain texture") and `DistantPatches` meshes are not read, because no installed
  route has them to test with; beyond 1.45 km the ground fades to `DistantTerrainColour`. The quality options (512-texel levels, 2 detail levels) are not offered;
  forward-lit `ModT1Detail` (detail added after lighting) is not used. Look at the ballast and grass close up by hand.
- Route map (`../tsc-spec/specs/route-map.md`): not drawn, because the engine has none yet: dispatcher
  search paths and reversing points. No joystick axes or pad shortcuts. Arial and Verdana are the built-in Liberation Sans. Momentum after a drag
  is worked out in 60ths of a second, so it is the same at any frame rate; the original moves the map its speed each frame
  (spec 14), so it goes further at a low frame rate
- Vehicle lights (lights.md rule 2): `CastShadow` shadows missing. Head and tail lights not yet seen lit in the viewer
  (try the HST in `Kuju/RailSimulator/PreLoad/OxfoPadd`, at night)
- Precipitation ramp (silverlining.md, Q101): real frame time capped at 1/15 s, target 0 above 1000 m (inferred height)
- Named shaders (formats/shaders.md, Q110): generated coordinates need scale 0.5 and offset 0.5 (`render/src/stages.rs`);
  unblended materials take the first pass's `AlphaOp`
- Game menus: what is left is in `tasks/E43.md`
- `ActivateEntity`: hides models and stops `Update`, but leaves the entity's lights, sounds and emitters as they were.
- Signals: one that is also a speed sign (`cSignalComponent::WriteSpeedSignText`) writes nothing; no installed route has
  one. Level crossings: no road traffic; a resumed save does not call `SetState` (Q89)
- GPU memory (`viewer/src/budget.rs`, `gauge.rs`): tried with made-up limits and refusals on an Intel laptop, not on a
  card of its own that is really full. If wgpu cannot even make its copy buffers, it loses the GPU, and the drive with it
- Start of a scenario: some 1200 signal scripts call `ActivateNode` 230 000 times a frame for the first ten frames
  (160 ms each on the laptop). The calls are the scripts' own; only a faster Lua call path would help
- Road junctions (`2_lane_tar_t.xml` and the like, a few hundred on `00000001…`) are models, not outlines, and are not
  drawn: gaps where roads meet. Models along sections (track.md) not yet compared with the running game

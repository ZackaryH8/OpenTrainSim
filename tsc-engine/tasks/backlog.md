# Backlog

- Junctions: traverser / turntable / road pattern entry lists not decoded; scenario `JunctionSave` not applied (match node by
  position); no Lua / dispatcher `setState` caller; no run over a real junction on route `00000001…`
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
  12:00 in `Initialise`. Only the Deferred Mode light (not the back fill and up light of rule 8). Cab and lamp
  lights absent, so nights are very dark. Weather extension blueprints: none installed loose, parser untried on a real one

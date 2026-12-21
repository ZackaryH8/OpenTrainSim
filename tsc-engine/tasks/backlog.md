# Backlog

- Junctions: traverser / turntable / road pattern entry lists not decoded; scenario `JunctionSave` not applied (match node by
  position); no Lua / dispatcher `setState` caller; no run over a real junction on route `00000001…`
- Bogies / camera: route cant (roll is 0), per-end yaw memory, scenery lift
- Animation: coupling animations, flipped-car wheel direction, look at animated scenery and cab clips
- Trains: coupling, `MaximumConsistLength` / power filtering (Q24), destinations, `ValidBuildAndDriveRoutes`
- Diesel: start-up, field diverts, gearbox / converter (Q31)
- Controls: linked levers (rule 12), run-in to defaults
- Rendering: characters in rest pose, no rain on cab glass
- Models: single-file `viewer/src/loader.rs` doesn't use pack keys; `cross_section::tests::details_follow_each_other` fails
- Lua VM: no stack traces or variable names in errors (coroutine limits: Q22)
- Cab view: a driven car with no cab (Class 180 `MSL`) silently gets the chase camera; say so, or look from the nearest cab car
- Cab mouse pick: doesn't read `NONCOLLIDABLE` materials / `StartNoncollidable` (materials and named objects) or a
  `cHcSGCollisionNode` collision mesh, which replaces the drawn one. No installed loose-file cab has either (`.ap` cabs
  not checked). `../tsc-spec/specs/cab-input.md` rule 3

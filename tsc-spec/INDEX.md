# Subsystem index

Status: `none` · `stub` · `draft` · `verified` · `frozen` (see CLAUDE.md).
Keep "Open questions" short; details live in the spec file.

| Subsystem | Status | Spec file | Open questions |
|---|---|---|---|
| Game architecture (plugins, singletons, vtables) | stub | specs/architecture.md | Which initialiser is which plugin? |
| Script lifecycle (load, Initialise, Update tick) | draft | specs/script-lifecycle.md | Restart, simulation speed-up? What reorders the update list? |
| Lua runtime (version, numbers, libraries, errors) | draft | specs/lua-runtime.md | Signal and scenario scripts not probed for libraries. Where are errors reported? Implemented in `tsc-engine/crates/lua` (own 5.0.2 VM). |
| Lua API surface (catalogue) | draft | specs/lua-api/README.md | 177 names; args/returns from public docs for most, 53 unknown. 13 of 18 object types and all 5 `SysCall` managers traced (S02). |
| Controls & control values | draft | specs/controls.md | `ApplyToConsist`, analogue input, defaults of controls without a cab element? |
| Train physics (traction, resistance, adhesion) | draft | specs/physics.md | Electric traction, resistance and gradient traced (T07, T08, T13, T14); adhesion and diesel static only. Small force loss on the Class 166 unexplained. Slip onset? |
| Brakes (air, vacuum, dynamic) | draft (air brake, handle valve, lever layer; first car checked against a capture) | specs/brakes.md | Pipe along the consist; compressor; loco brake; EP, vacuum, dynamic |
| Steam simulation | none | specs/steam.md | — |
| Consist, coupling & consist messages | draft (bogie and body placement); stub otherwise | specs/consist.md | How axle followers move with the PhysX bodies; coupling, reversing; message delivery order and direction? |
| Signalling & signal scripts | none | specs/signalling.md | Link/message propagation timing? |
| Track, routing & junctions | stub | specs/track.md | Class survey done. Follower overrides, node ribbon choice, which dispatcher runs, how consists use followers. |
| Scenarios, timetables & instructions | none | specs/scenarios.md | — |
| AI traffic | none | specs/ai-traffic.md | — |
| Time, weather & environment | none | specs/environment.md | — |
| Terrain drawing (ground textures) | draft | specs/terrain.md | Triangle diagonal? Detail and distant textures. |
| Animation, nodes & cab display | draft | specs/animation.md | — |
| Sound | draft | specs/sound.md, specs/sound-train.md | crates/sound |
| Camera & input | draft (external / chase camera only) | specs/camera-input.md | Key bindings, base FOV, yaw/pitch signs; other cameras not read. |
| Cab mouse input (click, drag, hover) | draft (static) | specs/cab-input.md | Does a drag skip `OnControlValueChange`? Ray origin matrix not traced to the camera. |
| Save / load | none | specs/save-load.md | — |
| SERZ container (`.bin` and most data) | draft | specs/serz.md | Game's reaction to bad files? |
| File formats (every extension) | draft | specs/formats/README.md | Structures solid, field meanings thin; loose vs `.ap` priority? `.dlg` controls undecoded. |
| Trace tooling (tq, hook log format) | draft | traces/README.md | Hook built (T12, tools/hook/), first live capture read cleanly by tq (2026-12-18). `Register` records and `tools/probe/` added 2026-12-19. |

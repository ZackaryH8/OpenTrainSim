# TODO

Handoff format: `> Handoff (YYYY-MM-DD): what was done.` / `> Next: what to do first.`

## Open

- [x] **C01 Cab mouse input.** Done (spec `cab-input.md`): `world::CabElement`, `render::PickMesh`, `viewer::cab_input`,
      `viewer::cursor`; left click and drag work the cab, the right button looks round, tooltip and the game's hand cursors.
      > Handoff (2026-12-21): checked on the Class 166 by the ignored test `cab_mouse_works_the_166` (all input nodes in
      > sight from the seat; drag, notch, held button); not tried by hand in the window. Assumptions Q66.
      > Next: click through a cab in the window; trace a throttle drag (spec open question, `OnControlValueChange`).
- [ ] **E41 Driver's HUD.** Done: `viewer::hud` (F3 minimal, F4 full, F5 debug panel), drawn with the game's
      `data/textures/frontend` pictures; speed, limit, clock, levers, brake pressures, track display, camera buttons.
      > Handoff (2026-12-21): not done: mouse clicks on the HUD, next stop and ETA, signal aspects, platform and
      > siding names, per-traction layouts (`Dialogs/HUD/*.dlg`), steam. Guesses are Q61-Q63.

- [ ] **E40 Sound.** Done: `crates/sound` (spec `sound.md`): `.dav` decode with loop points, sound control files (SERZ and XML),
      controllers, loops, all 9 oneshot triggers, instance groups, modifier chains, importance and voice stealing, the game's
      RNG, a software mixer (intro/body/outro, pitch, distance gain, pan, Doppler), WAV writer and a pipe player; examples
      `render` (a real Class 156 engine file crossfading idle to N6 over an `AudioRPM` sweep) and `inspect`.
      > Handoff (2026-12-20): wired into the viewer (`viewer/src/audio.rs`): sound blueprints of each vehicle -> `ProxyName` -> proxy file, all controls fed by name, listener from the camera, piped to pw-cat/paplay/aplay (`NO_SOUND=1` disables). Loads 8 controls on a Class 156; not yet confirmed audible.
      > Handoff (2026-12-21): output checked in IDA and written into sound.md ("Output"): panning is now OpenAL Soft 1.20.1's own (far ear silent at 90°, behind quieter than ahead, stereo samples at ±30°), sounds sit at their child's place on the vehicle, and `Cab`/`Passenger` sound blueprints of the vehicle the camera is in play at the camera. `OnCameraEnter(cabEnd, passenger)` / `OnCameraLeave()` are now raised on entering/leaving the cab (Class 156 sets `InCab` there; ignored test `the_156_knows_when_the_camera_is_in_its_cab` passes). `SetParameter`, `DistanceTravelled` fed; `SOUND_REPORT=1` lists controllers never set. Not checked by ear.
      > Handoff (2026-12-21, IDA): train sound spec written as `tsc-spec/specs/sound-train.md` (sound component lifecycle: a `Cab`/`Passenger` component has no proxy unless the camera is in that vehicle's cab/passenger view; exact per-frame controller feed; audio consist: only 3 vehicles and 3 bogies switched on around the camera, bogie `JointCount` from moving joints and track `DistancebetweenJoints`/`JunctionClatterDistance`, `Curvature`, `Acceleration`, `DistanceToConsist`, `JetFighter`). sound.md corrected (`Speed` = |velocity|). 32 IDA functions renamed.
      > Handoff (2026-12-21): the viewer follows sound-train.md (component start/stop, 3 vehicles and 3 bogies, bogie proxies, joints, curvature, acceleration, `AnimationTime_*`; `consist_sound.rs`, `track_sound.rs`). Checked with ignored tests on the Class 156 and installed routes, not by ear. Not done: consist-wide track sounds, couplings, derailment, brake/slip/impact/cargo controllers (Q59), `ControlType` (Q58).
      > Next: confirm by ear. Research left (sound-train.md "Not researched yet"): `cAudioTrackState::update` junction flags, consist sources' proxies and `D`, couplings, derailment; Q57, Q58; ambient, volume banks, effects (0x180d151e0).
- [x] **E18 Animations.** `.ban` reader (all 1508 files read), `animation` crate (clips, exterior state machine), per-car
      `render::NodePose`, Lua clip calls with IDA semantics, exterior/cab/visibility/multi-ref-lever animations, scenery
      auto-animation, wheel spin from `Axle.Radius`/`NodeId`. Spec: `animation.md`.
      > Handoff (2026-12-20): verified end to end on the 375 doors (screenshots differ open vs closed) and wheels by test; scenery auto-animation and cab clips are built but not eyeballed.
      > Next: bogie yaw (`cBogey::ApplyYawToNode`, consist.md rule 9; part of E10), coupling animations, flipped-car wheel direction, look at an animated scenery object.
- [x] **E10 Bogies and chase camera polish.** One follower per bogie so long vehicles bend round curves
      (`BogeyPivotX` in the vehicle blueprint gives the pivots); the chase camera is a fixed offset behind
      the model and jumps at the end of the track.
      > Handoff (2026-12-21, IDA, spec only, no code): bogie and body placement written into `consist.md` "Placing bogies and bodies"
      > (rules 7-9: bogies sorted by `BogeyPivotX`; bogie pose from its first/last axle followers; body from front/rear bogie +
      > `PivotOffset`, roll from the front bogie; node yaw `cBogey::ApplyYawToNode`). Chase camera = the game's external camera,
      > new spec `camera-input.md` (orbit yaw/pitch round `CollisionCentreY`, distance 3-100 m starting at 15, 50 ms smoothing,
      > accelerating zoom, lens zoom on the wheel, lift above train vehicles by 6 m and terrain by 1 m, 0.5 s target switch). 28 IDA functions named.
      > Next: implement rule 9 with one `TrackFollower` per axle (`BogieBlueprint::axles` already has `HorizontalOffset`; add
      > `PivotOffset` to the reader), feed `ApplyYawToNode` into `render::NodePose`, then replace the fixed chase offset with
      > camera-input.md rules 3-6. Open: key bindings and yaw/pitch signs (check by eye), base FOV, axle follower movement in the game.
      > Handoff (2026-12-21): done: cars stand on axle followers (`viewer/src/place.rs`), `Geometry` nodes yaw, orbit camera (`chase.rs`, rules 1-7; Q64, Q65). Not done: route cant (roll is 0), per-end yaw memory, scenery lift.
      > Next: in the window, check by eye the camera's mouse / key directions and a bogie on a tight curve.
- [ ] **E02 SERZ writer.** Tree → bytes; reading the result back gives the same tree.
      Spec: ../tsc-spec/specs/serz.md → crates/serz
- [ ] **E03 SERZ command-line tool.** Dump a file as XML; check a folder of real game
      files and report any that fail to parse.

- [x] **E17 Run real scripts on the vehicles.** Done: `world` reads each vehicle's and engine simulation's script name
      (`VehicleBlueprint::script`, `EngineSimBlueprint::script`); `viewer::drive::Drive` loads them through `Library::read`
      (loose or in `.ap`), gives every vehicle of the train a `VehicleObject`, tells them speed, effort, mass and gradient each
      frame, runs `ScriptHost::frame` and moves the levers through `OnControlValueChange`, and delivers consist messages along
      the train (Q25). A driven vehicle with no script keeps the old `ControlSet::update` + `split_combined`.
      > Handoff (2026-12-19): the Class 166 DMOS script splits `ThrottleAndBrake` into `Regulator` itself (test
      > `cargo test -p viewer scripts_drive -- --ignored --nocapture`; `TRAIN="GreyYellow (3 Cars)"` runs the 375).
      > (Corrected 2026-12-20: the 375's script does write `Regulator` in Expert mode, Q26; `Drive` keeps `split_combined` only for
      > a vehicle whose script never writes it.) Checked in IDA: consist message direction
      > (Q25, spec updated). Not checked against the game: `has_key` / `is_player` values, `tractive_effort` units, per-car
      > speed sign for flipped cars, the `arg` table flag (read off the scripts), nothing against a live trace.
      > Found later: levers are chosen by difficulty and keys by the vehicle's input mapper (Q26, Q27). Done: keys now come from the vehicle's mapper at Expert (`world::InputMapper`,
      > `VehicleBlueprint::mappers`, `Drive::key`); the arrow keys are gone; keys drive only in the cab / chase camera.
      > Next: read the `CombinedThrottleBrake` component (IDA `GetRegulatorFraction`, 0x180bec980) so un-scripted vehicles need no
      > `split_combined`; the panel's throttle slider and `status()` still use the old power/brake lever choice; mappers for
      > other levels (a level setting).
      > Handoff (2026-12-19): mapper lookup checks singular/plural `InputMapper(s)` folders directly and under
      > `CommonResource`; Class 156's `156_AP.bin` is found there. Script reads strip leading `Assets/` from `require` paths.
      > The mapper resolver is still path-based; IDA exposes `iInputMapper::FindInputMapper(name)`, so confirm its global lookup before replacing this fallback. Child `getNearPosition` now returns the vehicle position to unblock Class 156 traction updates; exact node coordinates remain Q30.
      > Follow-up (2026-12-19): IDA confirms `cPosOri::Lua_getNearPosition` resolves a position/orientation component, obtains its position, pushes three numbers, and returns zero values if lookup fails. Vehicle blueprints now expose their numbering-list CSV reference; spawned vehicles take a real number from that list instead of an invalid synthetic placeholder (AP Class 156 uses suffixes such as `156401;D=0;Config=RR;L=1`).
      > Static (IDA) checks done: consist messages (Q25), key start/stop on controls (rule 3, Q28), `cScriptComponent` calls
      > (`GetSimulationTime`, `IsExpertMode`: every script has them; without them the 375 ran in simple mode).
      > Fix (2026-12-21): both also answer the `*:` form (`Call("*:GetSimulationTime", 0)`), which
      > returned nothing before. Tested in `lifecycle.rs`; not run against a real script.
      > Handoff (2026-12-20): checked against IDA and written into controls.md: the target field and its idle sync (Q29, no code
      > change), stop actions and notch choice (rules 9-11 match), `ToggleControl` (was wrong: compared the value with the middle,
      > now the stored target with the minimum, `drive.rs`), the key path (the mapper's control goes straight to the container;
      > the `Regulator` redirect is HUD only, Q27), Q26 (the 375 script writes `Regulator`), `SetStateName` / `SetDebugDisplay`
      > (stored per script, nothing else). IDA names added for all of these. Not run against the game: `Toggle` and the new
      > calls have no capture.
      > Handoff (2026-12-20): checked in IDA (lua-api specs written): `GetIsPlayer` and `GetIsEngineWithKey` push 1/0 numbers
      > (already so); the player flag is the consist's, so every vehicle of the driven train now answers 1, the key only the driver.
      > `GetConsistLength` = sum of coupler distances; `GetConsistType` stays 0 (blueprint property, none for a viewer train).
      > Speed and effort take the sign of each vehicle's facing (spec, traced); acceleration is shared. The Class 166 now has
      > power: `cDieselHydraulicSubSystemBlueprint` reads like diesel-electric (Q31, gearbox/converter not modelled). Test:
      > both `scripts_drive` runs pass (375 effort 0.63 at full throttle, as traced; 166 reaches 35 mph in 50 s).
      > Handoff (2026-12-20, later): `GetRegulatorFraction` read in IDA and written into controls.md ("Power the physics reads"):
      > power is `Regulator` / its maximum, else the `CombinedThrottleBrake` notch state (`Throttle` notch: 1 - position), else 0.
      > The engine never splits `ThrottleAndBrake`; `split_combined` (Q15) is deleted, so a script-less `ThrottleAndBrake` vehicle
      > has no power, as in the game. Added `Setting::identifiers` (notch names), `ControlSet::throttle_fraction` and
      > `set_combined_throttle`; the panel slider drives `CombinedThrottleBrake` through the notch.
      > Left: the brake side of a combined lever (`cEngineSimBrakeControl` 0x180bfa210, brake states) and the brake model itself;
      > mappers for levels other than Expert; Q31; a live-game trace of `Toggle` and the new calls.
      > Handoff (2026-12-21): script `io.open` / `io.lines` reads now resolve from the game folder (loose files only, any case),
      > which fixes the Class 156 livery config error. Writes still go to the viewer's working directory (`telemetry.lua`).
- [ ] **E18 Rest of the Lua API.** Done: base, string, math, table, coroutine, `os` time functions; `Call` on vehicles,
      engines, cab controls, nodes, animations, emitters, lights and signals; `SysCall` on the scenario managers and named
      objects; the lifecycle (script-lifecycle.md rules 1-16 except the save/resume reload, which is `ScriptHost::clear`
      plus loading again). Missing: steam (`Get`, `Set`, `GetFromArray`, `SubComponentUpdate`, `ApplyTorque`,
      `CheckOverspeed`, engine-simulation sub-components, `SetEngineValue`), consist message delivery along a consist (the
      host emits `Event::ConsistMessage`; the consist must call `OnConsistMessage` on the neighbour via
      `ScriptHost::deliver_to_object`), signal message routing (`Event::SignalMessage` ... `OnSignalMessage`), junction and
      link data for `SignalObject`, `GetNextSpeedLimit` / `GetNextRestrictiveSignal` / `GetCurvatureAhead` from the track
      model, camera and player callbacks (`OnCameraEnter` ...), `OnSave` / `OnResume`, scenario script loading from
      `ScenarioScript.luac`, time-of-day and season from the route. 53 API names have no spec yet.

- [ ] **E19 Brakes 1:1 with the game.** Spec: `../tsc-spec/specs/brakes.md`. Done: the lever layer, `physics::HandleValve` (all 23
      states), `physics::AirBrake` (aux charge, distributor, triple valve, retainers, force), `physics::BrakeGear` with the hand
      brake, the blueprint reader (`world::AirBrakeBlueprint`, `AirSystemBlueprint`), the consist runs it (`Consist::brake_force`),
      and the cab gauges `TrainBrakeCylinderPressureBAR` / `MainReservoirPressureBAR` are written into each vehicle's controls.
      The first car matches the Class 166 captures (0.44 -> 1.133 bar, 0.72 -> 2.066 bar, rates 20 / 15 psi/s, reservoir 9.65 bar,
      its draw on release and the compressor at 3.5 psi/s).
      > Handoff (2026-12-20): `LocoBrakeAssembly` is read from IDA (brakes.md "The loco brake": same factory and valve as the train brake; loco cylinder = max(own valve, train cylinder); force join is Q39), not built yet: needs `world` to read `LocoBrakeAssembly`, a second `BrakeGear` per `Car`, and its own control. Left: the pipe along the train (stand-in Q32),
      > EP / vacuum / dynamic brakes, per-axle `applyBrake`, the `EmergencyBrake` control (no spec). Done: `Consist::take_emergency_events` (enter / leave of the valve's `Emergency`; the viewer does not forward them yet). The game writes the gauge
      > controls only on the first car, and eight forms of `Call("Get", ...)` returned nothing (capture brake-3car-get), so Q32 stays
      > open: next is the working form of `Get` (read `cEngineSimComponent::Lua_Get` 0x180bd1ba0 further) or a native route.

## Later (needs more spec work)

- Lua runtime and script API (spec items S01, S02, T02, T04)
- Controls (T05), physics (T06–T08; a stopped train stays still, DIFFERENCES.md D01), consist messages (T09), signalling (T10)

## Done

- [x] **E11 Several vehicles in a consist, spawn points and a menu.** `world::SpawnPoint` (read from `ScenarioNetworkProperties.bin`:
      ribbon, distance, direction, name, power flags, destinations), `world::ConsistBlueprint` (`PreLoad/*.bin` trains and their
      fragments), model and coupler length on `VehicleBlueprint`. The viewer expands a ready-made train (`fleet.rs`), puts one
      model per vehicle on the track behind a spawn point (`Train::spawn`), and `Drive::open_consist` gives every vehicle its own
      `physics::Car`. On a route with no `--loco` / `--consist`, an in-window menu (`menu.rs`, text from `render::Overlay`, an embedded
      TrueType font) picks scenario, start and train; M reopens it. `--consist FILE --scenario PREFIX --spawn N` skips the menu.
      > Handoff (2026-12-19): 3 scenarios of route 00000001 have spawn points (Oxford, Reading, Paddington); 226 non-steam trains open
      > (`cargo test -p viewer -- --ignored`). Checked by screenshot only, the window keys were not tried by hand. Not done: bogies
      > (E10), coupling, `MaximumConsistLength` / power-flag filtering of trains (Q24), destinations, route-id filtering (`ValidBuildAndDriveRoutes`).
      > Next: try the menu in the window; E17 (scripts on the vehicles) so stock levers work; then E10.

- [x] **E15 Lua VM.** New crate `lua`: a Lua 5.0.2 interpreter in safe Rust. Loads the game's compiled scripts (`.out`, `.luac`)
      and source, single precision numbers, the 5.0 libraries (base, string with patterns and `format`, math, table, coroutine, a
      `io` files, a small `os`; no `popen` / `os.execute`, see Q19). Spec: `../tsc-spec/specs/lua-runtime.md`, `formats/luac-out.md` (layout now written down there).
      > Handoff (2026-12-19): all 669 loose scripts load (450 source through the new compiler, 219 compiled), and run their top level
      > plus `Initialise` / `Update` against stubs without a VM error. 79 language tests in `crates/lua/tests/lang.rs`.
      > About 200 ms for `fib(30)` in release. Check an install: `cargo run -rp lua --example check_scripts -- [--run] DIR...`.
      > Next: nothing needed in the VM; coroutine limits are in Q22. Stack traces and variable names in error messages are not done.
- [x] **E16 Script host.** New crate `script`: `ScriptHost` (one Lua state per script, `Initialise`, `BeginUpdate` / `EndUpdate`
      update list, `dt` cap of 1/15 s, pause, engine simulation `Setup` / `Update`, `OnControlValueChange` with the apply-or-game-applies rule,
      initial control reports, scenario `OnEvent` / `TestCondition`), `VehicleObject`, `SignalObject`, `ScenarioState`.
      Added `ControlSet::propose` and `apply` to `controls` for it.
      > Handoff (2026-12-19): 24 lifecycle tests in `crates/script/tests/lifecycle.rs`; all 450 loose `.lua` scripts run 200 frames
      > (`cargo run -rp script --example run_scripts -- DIR...`), the only errors left come from the test rig having no `RPM` control.
      > Next: E17 (use it in the viewer), then E18.


- [x] **E12 Diesel traction and the brake.** `physics::Controls` reads `TrainBrakeControl`; `Consist::step` brakes at lever × the blueprint's `MaxForcePercentOfVehicleWeight`/100 m/s² and holds a stopped train (a 1 in 50 slope holds, steeper than about 1 in 11 does not); `physics::Engine` is `Electric` or `Diesel` (speed curve, power limit, throttle curve or thyristor cap, build-up), read by `world::Traction::Diesel`.
      > Handoff (2026-12-19): Class 180 (`--loco .../Class180/MSL/180_MSL.bin`) accelerates headless to 40 mph in 30 s; brake and hold are unit-tested only, with assumed rates (Q17). The viewer's headless run has no brake option, so try `'` in a window.
      > Next: brake cylinder lag, brake power cut (`CylinderPressureForBrakeToCutPower`), `LocoBrakeAssembly` and wagon brakes, diesel start-up and field diverts, then E11 (several vehicles). Still not done from E14: linked levers, `OnControlValueChange`, the run-in to defaults.
- [x] **E14 Control schema.** `controls` crate (`ControlSet`: values, targets, notches, springs, spec rules 1-11 and 16-17), `world::VehicleBlueprint::controls` reads each control and its levers, `physics::Controls::read` takes `Regulator` and `Reverser` by name, and `viewer::drive` maps keys onto whichever levers the train has (Q14-Q16).
      > Handoff (2026-12-19): checked headless on the Class 375 (combined `ThrottleAndBrake`, split into `Regulator` / `TrainBrakeControl` by `controls::split_combined`, Q15) and the BR155 (separate `Regulator` and `TrainBrakeControl`). Not done: linked levers (rule 12, none found in blueprints), `OnControlValueChange`, difficulty beyond Expert, the run-in to defaults.
      > Next: E12. Physics should read `TrainBrakeControl` by name next to `Regulator` in `Controls::read`; the 375's brake notches are the negative part of `ThrottleAndBrake` and its default is -0.5 (brake applied), which has no effect until brakes exist.

- [x] **E13 Single-file model keys.** `viewer::loader::open_model` finds the pack key from the path (`.../Assets/<Provider>/<Product>/...`). Class 375 `--train` works.

- [x] **E09 Physics on the track.** `physics` crate (`Consist::advance`: electric traction, drag and rolling
      resistance, gradient, fixed 1/60 s steps, D01 stop), `world::VehicleBlueprint` / `EngineSimBlueprint` / `read_curve`,
      and the viewer's `--loco` driving with keys, a chase camera and a status line. See VIEWING.md.
      > Handoff (2026-12-19): Class 375 blueprint run alone on route `00000001…`: effort 0.63 at start (spec 0.629), 20.7 mph after 10 s, tops out near 100 mph, stops at the buffers. Unit tests reproduce the spec's coasting and full-power checks (`physics` crate). One vehicle only; electric only.
      > Next: E14 (control schema) first, then E12 (brakes, then diesel) so a train can be stopped and parked, or E11 (several vehicles). Junctions are spec item G03 first (Q10). The 4 spec checks I tested against are in `consist.rs` tests; gradient and the near-top-speed fade are untested against captures.

- [x] **E08 Track followers and moving trains.** `world::TrackGraph` and `TrackFollower` (move, cross nodes, turn round) and `world::point_at`; the viewer runs a model along the track.
      Spec: ../tsc-spec/specs/track.md. Try: `cargo run -rp viewer -- ROUTE --train MODEL.GeoPcDx --speed 20`
      > Handoff (2026-12-19): checked on route `00000001…` with a Class 166 coach: it stays on the rails and faces along them. Junctions take the first listed connection (Q10); at the end of the track the train turns round. One follower per model, no pitch, and `--time` runs the train that long.
      > Next: E09, or bogies (one follower per bogie, so long vehicles bend round curves). The chase camera is not done: fly to the train yourself.
- [x] **E05 `.ap` archives.** `assets::Archive` (stored ZIP reader) and `Library::read`, which tries the loose file, then archives in the folders on its path. Spec: ../tsc-spec/specs/formats/ap.md
      Check an install: `cargo run -rp assets --example check_archives -- GAME/Assets GAME/Content`
      > Handoff (2026-12-19): all 3 installed archives (7,142 files) read back fine. Only `Library::read` sees archives; `find*` and the viewer, `world` and `loader.rs` still use loose files only.
      > Next: nothing needed. Most players extract and delete their `.ap` files, so loose files stay the main path; use `Library::read` only where an archive fallback is cheap.

- [x] **E04 Scenario and route loading.** Typed data on top of the SERZ tree, from `.bin` or `.xml` → crates/world
      Specs: ../tsc-spec/specs/formats/bin-scenario.md, bin-route.md. Check an install: `cargo run -rp world --example check -- ROUTES`
      > Handoff (2026-12-19): all 7 loose routes and 91 scenarios load, but for 4 tile files that hold the wrong kind of data.
      > Next: show a route: terrain, then scenery, then track. Track ribbons and their curves are joined by id; routes still in `.ap` can be read with E05's `Library::read`, but don't prioritise them.
- [x] **E07 Scenery materials.** Flora, light maps, lamp glows, scrolling and changing textures, and the other
      `TrainBump…`, `TrainSpec…` and `TrainEnv…` shaders → crates/render
      > Handoff (2026-12-19): checked on trees, canopies, birds and a firebox. Shadow shapes no longer show; lamp glows show by day (Q06).
      > Next: E04, then terrain and scenery placement for a route. Characters are still in their rest pose, and cab glass has no rain.
- [x] **E06 Class 166 on screen.** `assets` loads models and textures, `render` draws them, `viewer` is
      the window with a free camera. Run: `cargo run -rp viewer -- MODEL.GeoPcDx` (`--help` for options).
      > Handoff (2026-12-19): matches the spec's looks at 60 fps on the Iris Xe; light and reflections are stand-ins (Q04).
      > Next: E07, then a route. Skinned models draw in their rest pose; 1,713 add-on models don't load (Q05).
- [x] **E01 SERZ reader.** Parse a SERZ file into a typed tree: string table, 255-slot
      record table, every value type, arrays, references, blobs, size hint.
      Spec: ../tsc-spec/specs/serz.md → crates/serz
      > Handoff (2026-12-18): `serz::read` done. Of 16,182 loose game files, all parse except damaged ones: 196 `.proxybin`, 1 `.tmp`.
      > Next: E02. `read` doesn't repair text-mode damage (formats/proxy.md); non-0/1 bool bytes aren't kept (Q03).

- [x] Scrambled add-on models (1,713 files): decoded and validated on all of them. `assets::read_model_with_key`,
      `Library::model_key`, spec `pack-encryption.md`. Handoff: the viewer's scenery loader uses the key; `loader.rs`
      (single file) does not yet. `cross_section::tests::details_follow_each_other` fails, unrelated.

> Handoff (2026-12-20): `TrackGraph` now follows turnout and three-way state (`set_state`, `set_points_towards`, `state`) and ends the track at 3+ connections without a pattern; tests in `follow.rs`.
> Not done: scenario `JunctionSave` is not applied (needs the node position, matching by position), no Lua/dispatcher setState caller, and the Class 166 run over a real junction on route `00000001…` is untested.

> Handoff (2026-12-20, later): slips (single, double) and crossings are now in `TrackGraph` from IDA, with tests; node slot = `PatternNodeIndex` checked on every shipped route.
> Next: traverser/turntable/road patterns need their entry lists from the route file (not decoded); scenario `JunctionSave` is still not applied.

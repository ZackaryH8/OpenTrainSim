# TODO

One line or two per open item. When worked on, replace the item's text with what is left; don't append history.
Findings go in the spec, not here.

## Game logic (from IDA)

Method: find the class vtable (`??_7<Class>@@6B@`), diff slots against the base, rename as you go, write the spec.
Skip editor and render classes (`*Editing`, `*Renderer`, `*Gizmo`, `*Save`, `kWin::`). Do in order.

- **G02** Plugin initialisers: unnamed callers of `cSingletonManager::Register`, managers per plugin, interface id lookup → architecture.md
- **G06** Brakes: vacuum, EP, dual, dynamic, `BrakeControl`, pipe pressure along the train; capture an air-braked train → brakes.md
- **G07** Signalling: `Network::cSignalComponent`, `cSignalProperty`, `cSignalLinkFinder`, `cSignalInitialiser` → signalling.md
- **G08** Dispatcher and driver AI (both dispatcher versions: why?) → ai-traffic.md
- **G09** Scenarios: `cScenarioManager`, `cScenarioAction*`, `cScenarioCareer` → scenarios.md
- **G10** Distant trains: `cSimLiteEngine*`, `cSimLiteVehicle` → physics.md
- **G11** Time, weather, save/load (lowest) → environment.md, save-load.md

## Other

- **F02** File lookup order in game: loose vs `.ap`, several `.ap`, `.xml` vs `.bin` → formats/ap.md, serz.md, luac-out.md
- **F03** Decode the `.dlg` control record → formats/dlg.md
- **F04** `.ban` key interpolation, rotation direction, unused top bit → formats/ban.md
- **T09** Consist messages: direction, ordering, return value, timing → consist.md
- **T10** Signal script messaging: timing and order → signalling.md

## Follow-ups

- C01: capture a Class 166 throttle drag (`OnControlValueChange`?); trace who calls `cControlContainer::SetCabTransforms`
- E10: how axle followers move with the PhysX bodies; camera move-flag key bindings; coupling and reversing → consist.md
- S01: repeat the Lua probe in a signal and a scenario script; find where errors are reported
- Lua API: the 53 names with no public source

Finished items up to 2026-12-21 are in `../docs/history/`.

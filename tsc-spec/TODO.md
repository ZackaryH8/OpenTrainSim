# TODO

One line or two per open item. When worked on, replace the item's text with what is left; don't append history.
Findings go in the spec, not here.

## Game logic (from IDA)

Method: find the class vtable (`??_7<Class>@@6B@`), diff slots against the base, rename as you go, write the spec.
Skip editor and render classes (`*Editing`, `*Renderer`, `*Gizmo`, `*Save`, `kWin::`). Do in order.

- **G02** Plugin initialisers: unnamed callers of `cSingletonManager::Register`, managers per plugin, interface id lookup → architecture.md
- **G07** Signalling: specified and implemented. Left: capture with AI trains or coupling (10/11); link `SpeedLimit` unit and `ApproachControl` values from a route that has them → signalling.md. Level crossings: specified; capture a drive over one (`OnConsistApproach` args, `SetState`) → level-crossings.md
- **G08** AI trains: where at a marker they stop, rescheduling, starting in portals, coupling jobs → ai-traffic.md
- **G10** Distant trains: `cSimLiteEngine*`, `cSimLiteVehicle` → physics.md
- **G12** Steam: heating, ejectors and compressor, simple control modes, troughs; run `cEngineSimSteam::update` in the oracle → steam.md
- **G13** Particles and road traffic: compare with the running game (puffs of one diesel, cars at a crossing) → particles.md, road-traffic.md
- **G11** SilverLining: compare a screenshot of `SL_Cloudy`, `SL_Overcast` and a clear sunset with silverlining-sky.md and silverlining-clouds.md. Location events → environment.md

## Other

- **M01** Menus: in-drive menus (pause, options); Build, Collection, Store, Live and TSA screens beyond navigation → menus.md
- **M02** Menus: return shapes of the scenario queries; check the quick drive shapes in IDA → menus.md
- **F02** File lookup order in game: loose vs `.ap`, several `.ap`, `.xml` vs `.bin` → formats/ap.md, serz.md, luac-out.md
- **F03** Decode the `.dlg` control record → formats/dlg.md
- **F04** `.ban` key interpolation, rotation direction, unused top bit → formats/ban.md
- **T09** Consist messages: capture to confirm (direction, return and immediate delivery read in IDA) → consist.md

## Follow-ups

- C01: capture a Class 166 throttle drag (`OnControlValueChange`?); trace who calls `cControlContainer::SetCabTransforms`
- E10: capture a coupling and an uncoupling (speeds, pivot gap) → consist.md
- S01: repeat the Lua probe in a signal and a scenario script; find where errors are reported
- Lua API: capture to check the statically read specs: `OnConsistApproach`, `GetControlTargetValue`, sub-component `Get`
- Track queries: which consist flag picks the secondary limit → track.md

Finished items up to 2026-12-21 are in `../docs/history/`.

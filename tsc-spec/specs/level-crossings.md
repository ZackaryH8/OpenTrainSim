# Level crossings

Status: draft (static analysis, the shipped scripts and blueprints, and one capture that never brought the train near)
Subsystem: signalling

A level crossing is a scripted object in the track network. The script does the work (warnings, barriers, sounds); the
game tells it how far the train is and, when the script says so, stops the road traffic.

## Data

**Route** (`Networks/Tracks.bin`). One `cOwnedEntity` per crossing, with components `cPosOri`, `cEditorSceneryRender`,
`Network::cLevelCrossingComponent` (`State`: `LC_STATE_OPEN` in the shipped routes), `cEntityContainer` and
`cScriptComponent`. A `Network-cLevelCrossingProperty` (`Entity`, `_offset`, `PointDirectionType` `e2Way`) on each
ribbon that crosses refers to that one entity. `Network-cLevelCrossingRoadProperty` marks a road; the installed Great
Western route has none.

**Blueprint** (`cLevelCrossingBlueprint`): `LevelCrossingComponentBP`, `ScriptComponentBP` (`Name`: the script),
`SceneryComponentBP` (a `cEditorSceneryRenderBlueprint`: the model is the editor's marker and is not drawn in the game)
and `ContainerComponentBP` with the children the script names: barriers or gates, lamps, ramps, infill, a sound.

**Where the children stand.** `cEntityContainer` / `StaticChildrenMatrix` in the route holds one 4x4 matrix per child,
in the blueprint's order (7 for 8 children: none for the last, the sound). It adjusts each child **in the child's own
frame**: a point goes through the route's matrix, then the blueprint's, then the container owner's. Confirmed in IDA:
`cEntityContainer::UpdateChildMatrices` (0x1806F6350, run on activation and after loading) builds, with row vectors,
child world = route matrix x blueprint child matrix x owner's world matrix, for every blueprint child that has a route
matrix (`vf8` pads the route's list with identity for each child, so every child gets one). Dynamic children (added at
run time) get their own matrix x the owner's. The entity's own axes are identity on the Great
Western crossing, so these matrices are what turn it to face the line. On that route every other entity's matrices are
identity. Applies to every placed container, not only crossings.
The owner's `Scale` is **not** in it: the matrix (`cPosOri::vf24_o40`, 0x1808FA7B0) is the stored axes and position only,
and `Scale` is a field of its own (`vf28_o40`, 0x1808FB320) that `cSceneryRender` reads for the entity it draws. So a scaled
object's children keep their size and distance. King's Lynn shows it: its rows of trees (`ATS_Near_Tree_Flexiirow_1`, scaled up
to 1.8) reach over the line if the children are scaled too.

## Telling the script of trains

Crossing properties are triggered by the same sweep of the consist as signal links (signalling.md, "Events on a
signal's track links"): 1250 m behind to 1250 m ahead, every frame, for code 8 only.
`cLevelCrossingComponent::vf12` answers code 8, and no other, by calling

    OnConsistApproach(front, back, speed)

`front` and `back` are the current signed distances to the train's two ends (the values `OnConsistPass` gets as its
third and fourth), `speed` the absolute speed of the consist the consist manager reports as current, m/s. Unlike
`OnConsistPass` there are no previous values, so it is called from the first frame a property is in range. Each property
in range calls it.

## Sounds

The `Sound` child is a sound blueprint (`cSoundBlueprint`, `Type` `Ambient`), so a `cSoundComponent` of the crossing
entity (sound.md). `Call("Sound:SetParameter", name, value)` is a plain controller set on that component's proxy: no
reset, no `setControllerBoth`. The component's root is the crossing, not a rail vehicle, so it runs whenever active
(group mask 7).

| Script | Control (`Audio/Ambient/…`) | Activation | What plays |
|---|---|---|---|
| `oxfo_padd_lc` | `UK/Point/Amb_P_UK_LevelCrossing` | 50 m | bell loops while `CrossingSound` is 0.5 to 1; motor one-shot when `GateMotor` moves past 0.5 |
| `sieg_hage_lc` | `Germany/Point/Amb_P_DE_LevelCrossing` | 400 m | loop on `AnimationTime_crossing`, one-shot on `AnimationTime_open`; the script sets nothing |
| `bath_temp_lc` | none: the blueprint has no sound child, though the script calls `Sound:SetParameter` | | |

`oxfo_padd_lc` sets `GateMotor` to 1 when closing and again when opening and never back to 0, so the motor is heard
only the first time a crossing closes. A listener further than 50 m when it is set hears it on coming within 50 m
(a proxy that is not active keeps the controller's previous value).

`AnimationTime_<name>` is fed from the animations of the root entity's own render component (sound-train.md). The
crossing entity has only the editor's marker, so by that the German sounds never play. Not checked in the game.

## `SetCrossingState`

Stored on the component. 0 also opens the road and 2 closes it: every `cLevelCrossingRoadProperty` linked to the
crossing tells the road traffic (`SetRoadOpen`). Names in the game: `LC_STATE_OPEN`, `LC_STATE_APPROACH`,
`LC_STATE_CLOSING`, `LC_STATE_CLOSED`, `LC_STATE_OPENING` (0 to 4, as the scripts number them).

`cLevelCrossingComponent::vf15_o8` calls the script's `SetState(state)` with the stored number, once (a flag in the
component, set after the first call). It is the component's slot-15 activation hook, `vf15_o8(bool)`, the same slot
that `cRailVehicle` uses to register or unregister itself and `cStoppingPointComponent` ignores when false. The crossing
ignores the bool, so the first activation of any kind runs it, provided the entity's script object exists at that
moment. Nothing but the vtable refers to it, and the capture (Quick Drive, fresh start) saw no `SetState` lookup, so the
call is either made before the script is attached (then it does nothing) or the hook did not run; treat it as never
called for a fresh start. A save that restores a stored state is where it would matter (not seen). In the hook the stored state is at +72 and the "done" flag at +76; it runs the script's `SetState(state)` once, and does nothing if no script object is attached yet.

## The shipped scripts

`oxfo_padd_lc`, `sieg_hage_lc` (UK and German half barriers) and `bath_temp_lc` (gates), in
`Assets/Kuju/RailSimulator/RailNetwork/LevelCrossings/`.

- `Initialise` calls `BeginUpdate`. The first `Update` forces the barriers open (`AddTime(+1000)`) and calls
  `EndUpdate`. Animation time 0 is **closed**, so `SetState` running before that first `Update` would leave the script
  thinking a barrier is shut as soon as it starts to close.
- Within the warning distance (600 to 1200 m, per script) lamps start; within the close distance (400 to 800 m) the
  barriers lower; 5 s after closing, once the train is 100 m past, they rise.
- Parts are addressed as children: `Barrier1:AddTime("open", dt)`, `Warning1:ActivateNode("lc_light_redleft", 1)`,
  `Sound:SetParameter("CrossingSound", 1)`; `*:BeginUpdate` and `*:SetCrossingState` address the crossing.

**ATS LevelCrossingPack** (King's Lynn, 93 crossings, 17 scripts). Each script gets its constants and helpers with
`require` from `Scripts/Common/lc_LEDUD_Common.out` or `lc_halo_common.out`, so it needs a Lua state (or `_LOADED`) of
its own. Sequence: amber 3 s from 1250 m, both reds together for one short flash (the script's own), then the reds
alternate and the barriers lower. The `_halo` scripts fade each lamp through nodes `redLeftFade_1` to `_9`, so the two
sides overlap at the faint levels.

## Seen (capture, `oxfo_padd_lc`)

`Initialise` then `BeginUpdate` at load; one `Update` when the game starts running, which calls `EndUpdate`.

## Open questions

- Whether `SetState` ever reaches the script (see above; a resumed save is the only case where it would matter).
- Where on the road `SetRoadOpen` puts its stop points. What traffic does at them: road-traffic.md, rules 10 and 20.
- `OnConsistApproach` itself has not been seen in a capture.
- Whether the German crossing is silent in the game (nothing seems to feed its `AnimationTime_*`).
- The crossing sounds have not been compared with the game by ear.

## IDA references

| What | Name | Address |
|---|---|---|
| Track event to `OnConsistApproach` | `Network::cLevelCrossingComponent::vf12` | 0x180B055F0 |
| Stored state to `SetState` | `Network::cLevelCrossingComponent::vf15_o8` | 0x180B058E0 |
| `SetCrossingState` | `Network::cLevelCrossingComponent::Lua_SetCrossingState` | 0x180B05BF0 |
| Per road property: stop or release traffic | `Network::cLevelCrossingComponent::SetRoadOpen_Visit` | 0x180B062D0 |
| Track event dispatch | `Network::DispatchPropertyTrigger` | 0x180B47820 |
| `Sound:SetParameter` | `cSoundComponent::Lua_SetParameter` | 0x180D1D5E0 |
| Placing a property | `Network::cLevelCrossingComponent::vf15` | 0x180B05060 |

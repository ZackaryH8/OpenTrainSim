# Scenario data (`Content/Routes/<route>/Scenarios/<scenario id>/**`)

Status: draft (structure), stub (field meanings)
Evidence: field census of 60+ scenarios. Container: [../serz.md](../serz.md). Class
fields: [bin-class-dictionary.md](bin-class-dictionary.md)

## Files

| File | Root | Content |
|---|---|---|
| `ScenarioProperties.xml` | `cScenarioProperties` | name, briefing, start time and date, season, weather, rating, player trains ([xml-files.md](xml-files.md)) |
| `Scenario.bin` | `cRecordSet` of `cConsist` | every train at the start |
| `InitialSave.bin` | `Scenario_<scenario id>` | starting state of junctions, turntables, traversers |
| `StartingSave.bin` | save data | seen twice; not analysed |
| `ScenarioNetworkProperties.bin` | `cScenarioNetworkProperties` | track markers, spawn points and rule changes this scenario adds |
| `Scenery/<tile>.bin` | as route scenery | extra objects |
| `ScenarioScript.lua`, `.luac` | — | [script](luac-out.md) |
| `<lang>.lan` | — | [translations](lan.md) |
| `<Lang>/*.html`, images | — | in-game message pages |
| `*.MD5` | — | [integrity files](integrity.md) |

`InitialSave.bin` wins over `InitialSave.xml`: `Scenario::LoadGame` tries `.xml` only if
there is no `.bin`. No other file was seen in both forms. `Scenario.bin` may be absent.

## Scenario.bin
- `cConsist`: list `RailVehicles`, front and rear track followers, an optional
  `Driver`, speed limit, direction, platform timer.
- Each vehicle is a `cOwnedEntity`: blueprint reference, name and components. The
  vehicle component is `cEngine`, `cWagon` or `cTender` and holds the running
  number, flipped flag, total mass, speed, velocity and track followers. Others hold
  control values, cargo level, engine simulation and script state.
- A **track follower** is a position on the network: ribbon GUID, distance along
  it, direction, height.
- `cDriver` holds the timetable: service name, final destination, start time,
  whether the player drives, and a list of instructions (stop at, pick up
  passengers, pick up fuel or freight, consist operations, trigger). Each has
  activation, texts, success and failure events, and one or more targets.
- Times of day are hour/minute/second integers, or seconds as a float.

## InitialSave.bin
Each entry is found by world position (four floats, not tile-based) and stores a
named state. Values seen:

| Item | States |
|---|---|
| Turnout | `straightOnState`, `turnOutState` |
| 3-way | `straightOnState`, `turnOutLeftState`, `turnOutRightState` |
| Single slip | `mainLineState`, `crossingLineState`, `slippingState` |
| Double slip | `mainLineState`, `crossingLineState`, `slippingState1` (others likely) |
| Turntable, traverser | position/rotation, velocity, target index, moving, loaded, flipped |

The slip and 3-way entries store both a current and a "from" state.

## ScenarioNetworkProperties.bin
- `Property`: pairs of ribbon GUID and one property to add, as in
  [bin-route.md](bin-route.md).
- `SimpleValuePropertyReplacement`: per ribbon, its GUID, length, start and end position,
  and the full list of plain properties (speed limit, electrification, line type, track
  rule, section…). Presumably these replace the route's own.

## Open questions
- Save games made by the player (none were available). → specs/save-load.md
- Units of speed fields; time base of float times (midnight?).
- Units of a target's `Duration`, `DurationSecs` and `DueTime`.

## IDA references
| Address | Name | Used for |
|---|---|---|
| `0x180d6b460` | `Scenario::LoadGame` | `.bin` before `.xml` |
| `0x180d6a9a0` | `Scenario::SaveGame` | writes the same files |

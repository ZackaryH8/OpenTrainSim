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
| `StartingSave.bin` | save data | the player's train for a rolling start: [save-load.md](../save-load.md) |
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
- Times of day are hour/minute/second integers, or seconds as a float. Speeds are in m/s.
- What the instructions do: [scenarios.md](../scenarios.md).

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
- `SimpleValuePropertyReplacement`: per ribbon, its GUID, edit count (`SimpleValuePropertyEditFlag`), length, start and
  end position, `RibbonExplicitDirection` and the full list of plain properties (speed limit, electrification, line type,
  track rule, section, ride quality, rumble). They replace **all** the route's own plain properties of that ribbon, and its
  explicit direction; signals, signs, markers and platforms stay (*static*). This is how a scenario changes a speed limit.
  - The replacement is dropped (trace "Modified ribbon: … removing scenario properties.") if the ribbon's own edit count in
    `Tracks.bin` is higher than the one saved, or the lengths differ by 0.001 m or more; also if the ribbon is gone
    ("Mising ribbon"). 22475 of the 24171 in the installed scenarios hold.

## Open questions
- `DurationSecs` (+0x1C): no reader found; assumed unused.
- Q24: who reads the spawn point `Allow...Consists` flags ("Driver instruction targets" below).

## Driver instruction targets (`cDriverInstructionTarget`)
Evidence: static analysis in IDA (2026-12-22). Field offsets are those of the class's serialization table (0x1816425A0..).

| Field | Offset | Meaning |
|---|---|---|
| `Timetabled` | +0x10 | bool |
| `Performance`, `MinSpeed` | +0x14, +0x18 | i32 each (dictionary order); `cStopAtDestinations::RuntimeUpdate` 0x1808CA280 reads +0x18 as the speed rule (below) |
| `DurationSecs` | +0x1C | f32, no reader found |
| `Duration` | +0x34 | u32 **seconds**, default 10 (ctor 0x1808A17B0 stores 10) |
| `ArrivalTime`, `DepartureTime`, `TickedTime`, `DueTime` | +0x48, +0x4C, +0x50, +0x54 | f32 seconds |

* **Q07, units.** `Duration` and `DueTime` are seconds. `DueTime` counts on the scenario's *elapsed* clock
  (`cTimeModule` +0x20 = seconds since the scenario started, `iTimeModule` slot 6 = `cTimeModule::vf6` 0x1805EF220), not time of day;
  time of day is `cTimeModule::vf7` 0x1805EF230 = (start offset + elapsed) mod 86400. `DueTime` is when the stop is to be
  *left*: the arrival deadline is `DueTime - loading time` (`cPickUpPassengers::RuntimeUpdate` 0x1808C81B0 computes
  `DueTime - vf35(target)` and fails the instruction 60 s after it; `TaskList::CreateDescriptionForInstructionAndTarget`
  0x180F3B650 shows arrival = start + `DueTime` - `Duration`, departure = start + `DueTime`, both wrapped at 86400).
  For an AI driver (`cDriver::OnDestinationReached` 0x1808B17A0) a timetabled target (flag +0x10) holds the train until
  `DueTime - now - 5 s` (not less than 1 s); otherwise it holds for the loading time minus 5 s.
* **Q78, arrival and loading.** Arrival is event driven (`cDriverInstructionTarget::IsAtDestination` 0x1808A7340 listens
  for a follower passing the target's property; the flag is at target +0x20 of the listener object). The instruction state
  then goes 2 -> 3 only while `|speed| < 0.1 m/s` (consist speed, `cPickUpPassengers::RuntimeUpdate`,
  `cStopAtDestinations::RuntimeUpdate`). In `cStopAtDestinations` the +0x18 value is a rule: 0 = succeed when stopped
  (`|v| < 0.1`), 1 = succeed when moving (`|v| > 0.1`), otherwise fail while `|v| * k > value` (k = `dword_181625BE0`, a
  unit factor). Loading time `vf35(target)`: **passengers** (`cPickUpPassengers::vf35` 0x1808C9700): `Duration` if it is
  over 35, else the platform entity's own time if it has one (> 0), else **35 s**. **Fuel or freight**
  (`cPickUpFuelOrFreight::vf35` 0x1808C7B70): the target entity's own value (slot 6 of interface `qword_18171D3D0`), 0 when
  there is none (a transfer point's, `cTransferPointComponent::vf6` 0x180ACFE90, is set to 0 when it is made and never changed, so
  it is always 0); `Duration` is not used. (The default `Duration` of 10 therefore never applies to passengers.)
* **Passenger stops, states and doors** (`cPickUpPassengers::RuntimeUpdate` 0x1808C81B0, Q91). States: 0/1 waiting, 2 arrived,
  3 stopped, 4 loading, 5 succeeded, 6 failed. 2 -> 3 once the consist speed is under 0.1 m/s; 3 -> 4 once **any
  vehicle of the consist reports its doors open** (interface `qword_18171D780` slot 9, the vehicles' `DoorsOpenCloseLeft` /
  `DoorsOpenCloseRight` controls); in 4 the platform controller's passenger transfer (`vf76`, 0 until it is done) is waited for,
  then the stop succeeds once every door is shut. If the target is no longer reached (the train has left the marker) in
  states 2, 3 or 4, the instruction fails ("Driving away"). The loading time `vf35` above is the transfer's length. A late
  arrival fails outside a career: [scenarios.md](../scenarios.md), "Passengers".
* **The door key (T).** `cRailVehicle::OpenCloseDoors` 0x180C08790, per vehicle: standing (< 0.1 m/s) at a platform marker
  found by the nested `cPlatformListener` (0x180C143D0; marker component interface `qword_1823B78F8` whose type, `+72` slot 3,
  is 1 = `eTrackMarkerBlueprintType_Platform`) with a platform beside it, it toggles `DoorsOpenCloseRight` if the platform lies
  on the positive side of the vehicle's own right axis, else `DoorsOpenCloseLeft`. Otherwise it toggles (shuts) whichever of
  the two is above 0. The marker's own position does not count: it is on the track's centre line.
* **The platform beside a marker** (0x180AACFF0, `cTrackMarkerComponent.cpp`; read from the disassembly). A line square across
  the track at the vehicle, 20 m to each side (0x18121E4C8), is tested against the networks. On the right of the ribbon's direction the
  platform loft nearest the track counts, if no other track lies between; failing that, the same on the left. With none the
  listener finds nothing and no door opens. That the loft's section must be a `cPlatformSectionBlueprint` is inferred (interface
  `qword_18171C7D0`), and fits the routes. Some stations have no such loft, only models (Hertford loop on route `00000029…`).
  Vehicle scripts (Class 365: `DoorReleaseLeft/Right` on U/O, `DoorModeSw`) animate the leaves and read these controls; they never
  set them. `cPickUpPassengers::vf35` uses the marker's `WaitTime` (interface `qword_18171D3E0` slot 7) as the platform's own time.
* **Markers on the HUD's track profile** (`kWin::cTrackProfile`, `cTrackProfile.cpp`; list built in `AddTrackMarker` 0x180F0B840, drawn by 0x180F07F70).
  Every track-marker property ahead (component interface `qword_18171D3E0`, positioned by its `cPosOri`) gets its display name as a
  label at its distance; a marker of type 1 (platform) also gets the station icon, `trackprofile_icons.tga` pixels (28,13)-(63,33) of
  64x64. Destination, siding and platform markers all show, so go-via points are on the line too.
  Positions are measured from the **rear** of the player's train (the walk starts there, 0x180F109D0), so the profile's window holds
  the train and what is ahead of it. A marker's stretch is cut off only at the rear: a train at a platform is inside its stretch,
  and the marker goes when the rear leaves it. The distance figure is (marker start - train length), left out when negative.
* **Q80, cargo and consist operations.** Freight and fuel: [scenarios.md](../scenarios.md), "Freight and fuel". `cConsistOperations` is
  handled in `cDriver::OnDestinationReached` only for AI trains (instruction type 8; target `Operation` (+0x24) 2 or 3 calls
  `sub_1808B99D0`, 4 calls `sub_1808B93E0`; anything else asserts "Unsupported AI consist op"). For the player they are
  done once the vehicles really are where they belong: task-list.md, "When a coupling job is done".
* **Q79, controls at takeover.** `Scenario.bin` has no control values, only `Time`, `FrameTime` and `CabEndWithKey`. Every lever runs
  in to its blueprint default at the start ([controls.md](../controls.md), rule 3a), the reverser too. Only a rolling start brings
  its own values.
* **Q72 / Q24 (driver side).** `cDriver` (Scenario.bin) has `ServiceClass` i32 (`cDriver` +0x194, `cDriver::GetServiceClass` 0x1808C15E0).
  Values (enum `eTrainType...` at 0x1812991C0): 0 Special, 1 LightEngine, 2 ExpressPassenger, 3 StoppingPassenger, 4
  HighSpeedFreight, 5 ExpressFreight, 6 StandardFreight, 7 LowSpeedFreight, 8 OtherFreight, 9 EmptyStock, 10
  International. `cDriver::vf25` 0x1808BFDE0 is true for 4-7 (freight) and picks the *secondary* speed limit, see
  [track.md](../track.md) "Speed limits".
* **Q24.** The spawn point's `AllowOverheadWireConsists` (+0x8C), `Allow3rdRailConsists` (+0x90),
  `Allow4thRailConsists` (+0x94) and `MaximumConsistLength` (+0x98) are copied into the scenario manager's spawn record
  (`cScenarioManager::vf77` 0x180C9D830: three bools) and edited in `kWin::cScreenSpawnPointProperties` 0x18101A530; no
  runtime filter on them was found (not exhaustive). `ValidBuildAndDriveRoutes` is blueprint +0x150. Nothing found
  contradicts the engine offering every non-steam train.

## IDA references
| Address | Name | Used for |
|---|---|---|
| `0x180d6b460` | `Scenario::LoadGame` | `.bin` before `.xml` |
| `0x180d6a9a0` | `Scenario::SaveGame` | writes the same files |
| `0x180ce7bb0` | in `cScenarioNetworkProperties.cpp` | lays the changes on the network, drops those that no longer fit |
| `0x180ceb0e0` | `cScenarioNetworkProperties::getSimpleValuePropertyReplacement` | what a replacement is saved from |
| `0x180b1bf20` | `Network::cNetworkRibbon` slot 33 | edit count and length checks, then the new list |
| `0x180afbf60` | `Network::cTrackRibbon` slot 33 | the same, then the explicit direction |

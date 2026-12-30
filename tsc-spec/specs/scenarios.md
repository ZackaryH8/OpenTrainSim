# Scenarios, timetables and instructions

Status: draft (static analysis; the tutorial and one career scenario driven in the engine)
Related Lua API: [OnEvent](lua-api/OnEvent.md), [IsAtDestination](lua-api/IsAtDestination.md),
[UnhideDriverInstruction](lua-api/UnhideDriverInstruction.md), [ActivateCamera](lua-api/ActivateCamera.md),
[LookAt](lua-api/LookAt.md) and the other `SysCall` functions of the managers ([README](lua-api/README.md))
Evidence: IDA (2026-12-22 to 2026-12-27), the data of the installed scenarios. File layout:
[formats/bin-scenario.md](formats/bin-scenario.md). What the player is shown: [task-list.md](task-list.md).
Finding the way: [dispatcher.md](dispatcher.md). Saving: [save-load.md](save-load.md).

## Purpose
A scenario places trains, gives the player's driver a list of instructions, runs a script, counts what the driver
does wrong and decides when it is over and whether it was a success. A career scenario also keeps a score.

## Scenario classes
0 free roam, 1 standard, 2 timetable, 3 career, 4 tutorial, 5 template (Quick Drive), 6 relay, 7 none.
`IsCareerScenario` is class 3 and not being edited.

## Instructions

An instruction has targets, an `ActivationLevel`, `Active`, texts, and events for success and failure. A target is
in one of these states: 0 inactive, 1 active, 2 reached, 3 arrived (standing), 4 ticked (doing the job), 5 succeeded,
6 failed. Entering 3, 4, 5 and 6 stamps the arrival, ticked and departure times (6 stamps those that are still 0).

1. **Current instruction**: of those that are `Active` and not satisfied, the one with the highest `ActivationLevel`; the
   first of them if several share it. The final destination's own instruction is not counted.
2. Targets are done in order. The next becomes active when the one before is 5 or 6, so a failed target does not end the
   instruction: the later ones still have to be done.
3. The instruction is satisfied when every target is 5 or 6. It succeeded if the **last** target did. An instruction
   without targets is never satisfied this way.
4. When it is satisfied: its text is shown (`TriggeredText` or `UntriggeredText`, by success; `DisplayText` if that is
   empty) under "Instruction complete" or "Instruction failed", without a title for a trigger. It is left out if this was
   the last instruction and its last target is also the final destination. If the matching `…TextToBeSavedMessage`
   is set, it becomes a recorded message that the player can hear again. Then `TriggerTrainStop` puts the
   `EmergencyBrake` on if it is under 0.1 (scored against nobody), `TriggerWheelSlip` starts a wheel slip, and
   `SuccessEvent` or `FailureEvent` goes to the scenario script's `OnEvent`.
5. **The end.** With no instruction left, the driver's `FinalDestination` counts: if it is the last instruction's last
   place the scenario ends at once with that instruction's text; otherwise when the train is at that marker, with "Final
   Destination Reached!" if there were no instructions. A target with `ScenarioChainTarget` goes on to another scenario.
6. **Success** is what the script said (`TriggerScenarioComplete`, `TriggerScenarioFailure`), otherwise that no target is in
   state 6. At the end, operational error 10 is counted if the player's train is not made of exactly the vehicles the last
   job asked for, and the emergency brake goes on if the train moves faster than 0.1 m/s.

### Stops (`cStopAtDestinations`)
A `Waypoint` target succeeds as soon as it is active, reached or not. Otherwise by `MinSpeed`:

* **0, stand there.** 2 when any part of the train is on the marker; 3 under 0.1 m/s; 4 when the `Condition`, if there is
  one, is met (if it has failed, so has the target); 5 when 20 s have passed since the arrival. If it is `Timetabled` and the
  arrival was after the end of the minute of `DueTime`, that is, later than 60·(⌊`DueTime`/60⌋ + 1), it fails instead, except in a
  career, which scores it. Moving faster than 0.1 m/s in state 4 fails it ("Left early").
* **1, start moving**: done when faster than 0.1 m/s. **Any other value**: done when faster than that many mph. Both
  go from 2 to 3 at once and need no 20 s.
* Leaving the marker in 2 or 3 fails it ("Missed stop").

A career scores a timed stop by when state 4 began, against `DueTime` less the **time the stop is given**, in seconds: 0 with a
`MinSpeed` or at the final destination; else `Duration` if `DurationSet`, or if it is not 10 (the value it has when nobody
set it); else 20. At a plain marker (no platform, siding or destination): `WaitTime` + ⌊2 · its length / 17.9⌋.

### Passengers (`cPickUpPassengers`)
As a stop, but 3 turns to 4 when a door of the train is open. How long loading then takes is up to the platform, mostly 30 s
([passengers.md](passengers.md) rule 20). The *loading time* for telling when to arrive (`GetLoadingTime` 0x1808C9700) is something
else: `Duration` if that is over 35, else the platform's `WaitTime` if it has one, else 35 s. When the time is up both door controls are set to 0, and the stop
is over once the `Condition` is met too. It fails if it is `Timetabled` and loading began after `DueTime`; a career scores it
against `DueTime` less the loading time instead. The last stop of all, if loading began earlier than that, is over after 60 s at the
latest. Moving while loading (v² > 0.1) ends a career scenario (reason 11) and is operational
error 1 in the others. A door only opens at a platform: see "The door key" in
[formats/bin-scenario.md](formats/bin-scenario.md). Afterwards the train looks loaded, or empty with `UnloadPassengers`;
a driver with `UnloadedAtStart` begins with an empty train.

### Freight and fuel (`cPickUpFuelOrFreight`)
2 on the marker, 3 under 0.1 m/s, 4 as soon as a vehicle that this instruction has not counted yet is loading (or unloading,
by `PickingUp`). It ends when no vehicle of the train is transferring any more and the `Condition` is not 0: failed if it
is `Timetabled` and began after the end of the due minute, else by the condition. Leaving in 4 counts as done (a career adds
"Left early"); leaving in 2 or 3 fails it.

### Coupling jobs and triggers
Coupling jobs: [task-list.md](task-list.md), "When a coupling job is done". A trigger notes the time when it is first
looked at and is done `SecondsDelay` later.

## Freight and fuel

* A vehicle's hold is one of: container, bulk, coal, diesel, water, passengers. Its size: `Capacity`, or a container's
  `MassInKg`. At the start fuels have the level in the vehicle's `InitialLevel` list; freight is full with `IsPreLoaded`
  and otherwise empty.
* Weight: bulk is in tonnes; containers and fuels in kg; passengers 73 kg each.
* The player's load key asks every vehicle of the train. A vehicle starts a transfer if a transfer point's `CargoType` is its
  own, the point's direction allows it (`TransferLoadOnly`, `TransferUnloadOnly` or both), the hold is not full
  (0.001 short of it) or empty (0.001), and, for bulk and fuel, the point's `TriggerBox` overlaps the hold's.
* Bulk and fuel move at the point's `TransferRate` per second until full or empty, between the point's "Activate" and
  "Deactivate" animations. A container is lifted by the animations `MoveToDefault`, `MoveToContainer` and `MoveToTransfer` and
  is on the vehicle at the end. A vehicle that moves during a transfer ends it and counts operational error 1 once.
* Diesel use per hour, while the engine runs: I + (M − I) · max(0, mean of (rpm − idle)/(max − idle) over the engines), with M
  = `DieselUsedPerHourAtMaxPower` and I = `DieselUsedPerHourAtIdle`. An empty tank stops the engine.

## Operational errors

Every scenario counts these (`cErrorMonitor`). Speeds are compared in whole units of the route (mph or km/h).

| Type | When |
|---|---|
| 1 | the train moved while loading |
| 2 | a signal was passed at danger, unless that ends the drive (option 15, or a career: reason 10) |
| 3 | the driver pressed the emergency brake |
| 4 | the safety systems braked: AWS, TPWS, speeding with option 14, `CheckOverspeed` |
| 5 | seconds of speeding: ⌊speed⌋ above the lowest limit over the whole train |
| 6 | seconds of rough riding: faster than 0.5 m/s and accelerating by more than twice the lowest `MaxComfortableAcceleration` of the train (those over 0.01) |
| 7 | seconds of wheel slip: a wheel turns faster than 1.1 or slower than 0.9 times what the train does |
| 8 | the horn (`Horn` above 0.01) sounded between sunset and sunrise away from a whistle board, once per sounding |
| 9 | a whistle board was passed without sounding: within 50 m of a board that faces the train |
| 10 | the wrong vehicles at the end |

Who pressed the emergency brake is kept until it is released: 1 the driver, 2 the safety systems, 0 the scenario (which
counts nothing).

**Reasons for a drive to end early**: 1 derailment, 2 plugs melted, 3 no fuel, 4 no water, 5 fatal blowback, 6 collision,
7 off the path, 8 another train off its path, 10 signal passed at danger, 11 moved while loading (career).

## Ride comfort

The game stands a body on the driver's vehicle and measures how far it leans.

1. The body: 0.07 t, a capsule 2.0 m between the centres of its ends and 0.1 m in radius, held upright at its foot by a joint
   with spring 2.0 and damper 0.3 that swings π/4 at most.
2. For the lean to each side, d is the sine of the lean less 0.05 (not under 0), and what is felt is asin(1.6 · d) g. Sideways
   and lengthways are measured separately.

## Career score

The rules are the scenario's `CareerRules`; what is missing has the default of the class. The score starts at the rules' start
score, never exceeds 1000, and counts as 0 if below. Gold, silver and bronze are 900, 750 and 500 unless the rules say
otherwise. L is the end of the due minute, as for stops.

| What | Points |
|---|---|
| Timed stop, arrived by L | + arrival points |
| Timed stop, s seconds late | arrival points − ⌊s · p · m⌋; p = late points per second; m = 1 in the first minute, then ⌊s/60⌋ · late multiplier |
| Carriages not at the platform (rules' `CodeVersion` over 4) | − missing carriages · carriages penalty |
| Accuracy at a stopping point, x metres off (1000 if the marker has none) | ⌊bonus − min(x · penalty, most) + 0.5⌋ |
| Left early; missed stop | − their points |
| Speeding | every check (seconds e): −⌊⌈over⌉ · e⌋ · max(1, ⌊(seconds of this spell / multiplier seconds) · multiplier⌋) |
| Force along the train or sideways above its limit, from 5 s after the start | every check: −⌊worst g since the last · points per g⌋ |
| Emergency brake while moving; wheel slip | − their points each second |
| Emergency button pressed by the driver | − error points |
| Fuel above the threshold | − points per whole unit |
| Whistle board ignored | − its points |
| Wrong coupling | −500 ("Invalid Consist") |

**Defaults** (field of `CareerRules`): `StartScore` 0, `ArrivalPoints` 200, `LatePointsPerSecond` 1, `LateMuliplierPerMinute` 2
(sic), `CarriagesPenalty` 0, `AccuracyBonus` 200, `AccuracyPenalty` 1 per metre and `MaxAccuracyPenalty` 500,
`MissedStopPoints` and `LeaveEarlyPoints` 200, `SpeedCheckIntervalSec` 1, `SpeedMultiplierThresholdSec` 5, `SpeedMultiplier` 2,
`ComfortCheckIntervalSec` 1, `ComfortForceLimitG` 0.08 (along), `LateralComfortForceLimitG` 0.2, `PointsPerGPerInterval` 100,
`EmergencyBrakingPointsPerSec` 1, `WheelslipPointsPerSec` 5, `PointsPerOpError` 50, `FuelUsageThreshold` 500,
`FuelPointsPerUnitUsed` 1, `WhistleSignPoints` 0.

Fuel units: diesel as used; electric amps · seconds · 0.0001; steam × 0.005; the engine the player drives only.

## Named objects and placed cameras

1. `ScenarioProperties` lists `NamedEntity`: the GUID and name of an object. `SysCall` knows such objects by name.
2. A named object can be a **placed camera** (`cCinematicCameraUpdate`): a list of locations, each with a position, a field of view in
   degrees and `SecsOffset`. It starts at the first one and moves in a straight line to the next over that location's
   `SecsOffset`; the height, the way it looks and the field of view change evenly too, and it never rolls. It stays at the last
   for that location's seconds. Then the previous camera comes back, or the outside one, with its own field of view.
3. `ActivateCamera(name, time)`: an empty name does nothing. Names, in any case: `ExternalCamera`, `TrackSideCamera`,
   `CouplingCamera`, `CarriageCamera`, `YardCamera`, `CabCamera`, `HeadOutCamera`, `FreeCamera`, else a named placed camera. With
   `time` above 0 the previous camera comes back after so many seconds. Any other choice of camera, also by the player,
   cancels that.
4. `LookAt(name)`: a named object, else a vehicle by number; 1 or 0. The free camera turns to it at once and stops; it does not
   follow. The outside camera takes it as its target. Other cameras ignore it.
5. `JumpTo(longitude, latitude, height)`: only while the free camera is on; `height` is above the ground. See "Map projection" in
   [formats/xml-files.md](formats/xml-files.md).
6. `LookAtControl(control, lerpTime, duration, zoom)`: the cab camera comes on, turns and zooms evenly to the control over
   `lerpTime`, then follows it for `duration`; then the player has the view back. `zoom` is 0 (out) to 1 (in).
   `RestoreCameraToDefault(lerpTime)` goes evenly back to the seat's own view.

## Script

The scenario's script gets `Initialise`, `Update`, `OnEvent`, `TestCondition` and the rest as in
[script-lifecycle.md](script-lifecycle.md). The loading screen passes twice through the step that loads the script on a new
start: once before it loads the starting state and once before the drive begins. So the script's top level runs twice, the
first state being thrown away. A saved game loads it once. Nothing depends on the first load.

## Timing
The instructions are looked at once per frame of the simulation, after the trains have moved.

## IDA references

| What | Function | Address |
|---|---|---|
| Scenario manager, properties | `cScenarioManager`, `cScenarioProperties` vtables | 0x1812A8A68, 0x1812ACE70 |
| Current instruction | | 0x180C974C0 |
| Targets in order; satisfied | base `RuntimeUpdate`; `cDriverInstructionOrProp::OnSatisfied` | 0x180C835C0; 0x180C82AB0 |
| Target states | setState | 0x1808A1B20 |
| Stops; standing time | `cStopAtDestinations::RuntimeUpdate` | 0x1808CA280; 0x1808CD000 |
| Passengers | `cPickUpPassengers::RuntimeUpdate` | 0x1808C81B0 |
| Freight | `cPickUpFuelOrFreight::RuntimeUpdate` | 0x1808C6750 |
| Coupling; trigger | `cConsistOperations`; trigger | 0x1808C29F0; 0x1808CD800 |
| End, success | `OnScenarioComplete`; success | 0x180C96430; 0x180C9F0C0 |
| Load key; a transfer starts | `cConsist::LoadCargo`; `InitiateTransfer` | 0x180C206C0; 0x180AC8E30 |
| Bulk and fuel; container | | 0x180ACB650; 0x180ACAB50 |
| Levels at the start | | 0x180BB7F40 |
| Errors; early end | `cErrorMonitor::RecordOperationalError`; `GameOver` | 0x180C856F0; 0x180C853E0 |
| Horn and boards; comfort | | 0x180C86F90; 0x180C86A70 |
| Emergency button | `cEngineSimLocoBase::update` | 0x180BEB730 |
| Overspeed | `cEngine::CheckOverspeed` | 0x180BC9960 |
| Score | `cScoreController` vtable; accuracy | 0x1812ADB98; 0x1808A3AE0 |
| Cameras by name | `ActivateCamera` | 0x18091C3A0 |
| Script | `cScenarioProperties::LoadScript`, called by `cScreenLoad::update` | 0x180CF32E0, 0x180DDDA10 |

## Open questions
- None that the engine waits for. Not read: relay scenarios, and the achievements at the end.

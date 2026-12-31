# Controls

Status: draft
Related Lua API: [GetControlValue](lua-api/GetControlValue.md), [SetControlValue](lua-api/SetControlValue.md), [GetControlTargetValue](lua-api/GetControlTargetValue.md), [SetControlTargetValue](lua-api/SetControlTargetValue.md), [GetControlMinimum](lua-api/GetControlMinimum.md), [GetControlMaximum](lua-api/GetControlMaximum.md), [ControlExists](lua-api/ControlExists.md), [LockControl](lua-api/LockControl.md), [OnControlValueChange](lua-api/OnControlValueChange.md)
Evidence: capture `capture-20261218-220015` (Class 166, throttle and reverser moved by the player) with `tq track ... OnControlValueChange --min 0.004 --script <front engine>`; settings read from the vehicle's own blueprint. Points marked *static* come from static analysis only.

## Purpose
Every lever, switch, button and gauge of a vehicle is a named number. Player input, scripts and
the engine simulation all read and write these numbers.

## Inputs
Settings of each control, from the vehicle blueprint:

| Input | Units | Range | Source |
|---|---|---|---|
| Name | - | - | `ControlName` |
| Minimum, maximum | control's own | any, e.g. -1 to 1 | `MinimumValue`, `MaximumValue` |
| Default | control's own | within the limits | `DefaultValue` |
| Speed | value units per second | 0 and up | `DigitalInputSensitivity` (keys) |
| Evenly spaced notches | count | 2 and up | `NumberOfNotches` |
| Listed notches | control's own | within the limits | `Value` of each notch |
| Rests in a notch | yes/no | | `RestInNotchedPosition` |
| Springs back | yes/no | buttons only | `AutoRelease` |
| Difficulty | StopGo, StopGoOnly, Intermediate, Expert | | `DifficultyType` |
| Links to other controls | list | | `ControlReference` entries of a `cInteriorMultiRefLever`: `ReferenceName`, `MinimumValue`, `MaximumValue`, `OutputAtMin`, `OutputAtMax`, `DisableInput` |

## Outputs
| Output | Units | Range | Consumer |
|---|---|---|---|
| Value | control's own | minimum to maximum | scripts, engine simulation, cab animation |
| Change report | name, 0, new value | | `OnControlValueChange` |

## Behaviour

### Setting a value
1. Any value that is set is limited to the minimum and maximum (*static*).
2. The cab animation uses the position `p = (v - min) / (max - min)`, or 1 if max is not above
   min (*static*).

### Moving a lever
3. A lever has a value and, while it is moving, a target. Holding a key sets the target to the
   maximum or the minimum (*static*; confirmed in IDA: the control container's `IncreaseControlStart` / `DecreaseControlStart`, vtable 0x181299a00 slots +208 / +224, copy the definition's maximum / minimum into the target, notched or not). `GetControlTargetValue` returns that stored target field whether or not a movement is in progress (0x180bae470 reads it without a flag test).
4. Each frame the value moves toward the target by `s · dt`, where `s` is the speed setting and
   `dt` is the same capped time step as in [Update](script-lifecycle.md). If the step would pass
   the target, the value becomes the target and the movement ends. With `s = 0` it jumps straight to the target.
5. `s` is in value units, not a share of the range: the reverser (range -1 to 1, `s = 1`) takes
   1 s from 0 to 1.

### Who applies the change
6. **The game does not change the value itself if the script handles it.** For each step it calls
   `OnControlValueChange(name, 0, newValue)`. If the script defines that function and it runs
   without error, the game does nothing more. The script must call `SetControlValue`, or the
   lever does not move (*static*; in the trace the Class 166 script makes exactly one such call
   for each of its 2,401 callbacks).
7. If there is no such function, or it fails, the game sets the value itself (*static*).
8. `SetControlValue` limits the value to min..max and stores it (value and ratio only: `cChildControl::SetValueClamped`, 0x180bb20e0, called by `Lua_SetControlValue`, 0x180bae1f0). It leaves the target and the movement flag alone, so a lever keeps moving towards its target while the script answers every step; it also does not call `OnControlValueChange`. So setting a control inside the callback is
   safe, and a script is not told about values that it or another script sets.

### Letting go
9. A lever that rests in notches moves to the nearest one, at the same speed `s`:
   - Listed notches: of the first two neighbours in the list that `v` lies between (either way round), the nearer one, the
     earlier in a tie; the last in the list if there is no such pair (*static*, `GetCurrentNotch` 0x180c41c50).
   - `N` evenly spaced notches: number `k = floor(p·(N - 1) + 0.5)`, value
     `min + k/(N - 1)·(max - min)`.
9a. The notches are those of the control's first evenly notched element, else of its first listed one, whatever its
    difficulty. If the control has a multi-reference lever, each link of the first one whose range holds the value (both ends
    included) puts the control it drives in its place, the last such link winning, even if that one has no notches. The value
    is still the lever's own, and so are the minimum and maximum of even notches (*static*, 0x180c41c50).
10. A notched lever that does not rest in notches stops where it is (*static*). So does a lever without notches.
11. A button that springs back moves to its minimum at speed `s`.

Confirmed in IDA (`cControlContainer::IncreaseControlStop` / `DecreaseControlStop`, vtable +216 / +232, call `cEngineSimCabControls::StopControl`; the three controllers `cEngineSimController_StopGo` / `_Intermediate` / `_Expert` share one `cEngineSimController::StopControl`): on a stop action the notch chooser `cEngineSimCabControls::GetCurrentNotch` answers "no notch rule" (the lever stops where it is, rule 10), "no notch found" (a spring-back element then sends the target to the minimum, rule 11, else the lever stops), or a notch value, which becomes the target (rules 9, 4). Evenly spaced notches use `k = floor(p·(N-1) + 0.5)`. The listed-notch scan walks the list in order and keeps the earlier notch on a tie.

11a. `ToggleControl` (vtable +240, `cControlContainer::ToggleControl`): the target becomes the maximum if the stored target equals the minimum, otherwise the minimum. A control that is idle has its value as target (rule 3a), so on a switch at 0 of 0..1 it goes to 1, and a 3-position switch standing at 1 of 0..2 goes to 0.
3a. (Related to rule 3.) The container's first update (0x180ba9f70) sets every control's target to its default, with the movement flag raised, whatever scripts did before, so a new control moves to its default.
   **Only controls with a cab element of a lever kind ever move** (levers, notched levers, push buttons, two- and three-way switches, multi-reference levers, geometry inputs): the
   step runs once for each such element, so a control without one keeps its value and its raised flag, and its script is never told. After that, each update copies the value into the target of every idle control (one with no movement and no exterior animation running) before stepping it. `SetControlValue` leaves the target alone until that update.

### Linked levers
12. A lever can drive other controls. The links are stored in the vehicle blueprint, in the
    driving control's `cInteriorMultiRefLever` element (see Inputs). `ReferenceName` names the
    driven control; `MinimumValue`..`MaximumValue` is the source range, `OutputAtMin`..`OutputAtMax`
    the output range. Inside the source range the output is linear; outside it, it stays at the
    nearer end (*static*, `cChildControl::SetValueClamped`, 0x180bb20e0).
    - The links act each time a value is set on the driving control (by a lever step, a drag or a
      script), whether or not it changed, and at no other time. The difficulty level plays no part.
    - The driven control's own limiting setter is called with the output, so it drives its own
      links in turn. Then the unlimited output is stored as its target and its movement flag is
      raised: if it has a lever element of its own, the next step reports it to its script.
    - Links that lead round in a circle are not guarded against in the original; the engine stops
      at a control it has already passed.
    - A link with `DisableInput` takes the driven control from the player for good: when the container is set up
      (0x180ba8090, 0x180bb1030) the control's active flag (+0x1C) is cleared. Keys (`IncreaseControlStart`, `...Stop`,
      `ToggleControl`), the cab mouse (`IsEnabled`, 0x180bb2a60) and the HUD (slot +0x170, 0x180badac0) then leave it
      alone. Scripts and the link still move it.

### Difficulty and locking
13. The player can use a control only at these difficulty levels (*static*):

    | Setting | Simple | Intermediate | Expert |
    |---|---|---|---|
    | StopGo | yes | yes | yes |
    | StopGoOnly | yes | no | no |
    | Intermediate | no | yes | yes |
    | Expert | no | no | yes |
14. A locked control ignores the player. Scripts can still change it (*static*).

### Lua functions
15. `index` selects between controls with the same name, counting from 0 (*static*).
16. For an unknown control, `GetControlValue`, `GetControlTargetValue`, `GetControlMinimum` and
    `GetControlMaximum` return nothing (nil in Lua), and the functions that set something do nothing.
    None raises an error (*static*).
17. `SetControlTargetValue` starts a movement as in rule 4, so `OnControlValueChange` is called on the way.
    The target itself is not limited (*static*): the value stops at the end of its range, and as it never gets to the target the
    script is told in every frame. What it is told is not limited either: one step past the end (`Advance`, 0x180bb2720).
    A step that lands on the target exactly does not end the movement yet; the next one does.

## Timing
- Lever movement happens once per frame, after the scripts' `Update`.
- (IDA, Q14) A control object is created with value 0 and target 0 (`cChildControl` constructor, 0x180b8bf30). The first container update (`cControlContainer::UpdateControls`, 0x180ba9f70) sets the target to the default and raises the movement flag; the following frames move it by `s·dt` through `Advance`, and each step goes through `NotifyValueChange`, so scripts see the run-in. There is no jump to the default except when `s` = 0.
- (*static*) That container update takes no `dt` and is not the per-frame step. A second copy of it (0x180bb3b00) is registered
  in `cControlContainer::vf22_o40` (0x180bab6f0) for event 14 of the cab model, which also only sends the controls off. The steps
  come from the driver manager: once a frame `cDriverManager::vf4_o8` (0x180898540) goes through every driver's train
  (0x1808ac0c0) and calls `AdvanceControls` (0x180bab940) with `dt` on each vehicle.
- (*captured*) After a fresh start a vehicle's script runs `Update` exactly twice before its first report, in all complete
  captures (Class 166, 365, 375, 156, 43, 47). So what it sets in the first is still exactly there in the second.
- In a new scenario each control that has a lever, button or gauge in the cab starts at 0 and moves to its
  default as in rule 4 (Class 166: `ThrottleAndBrake` to 0.25, `SimpleChangeDirection` to 1, both as in
  its data). A control with `s = 1` and default 1 takes 1 s.
- After a resumed save, each of those controls is reported once with its saved value, with no movement; one that was moving goes on. The order: [save-load.md](save-load.md), rule 4.

## Edge cases
- A slow frame moves levers by at most `s/15`.
- A short key press on a notched lever can spring back: 0.2 s moved the reverser to 0.22, and it returned to 0.

Checks for an implementation (Class 166, `s = 1`, notches 0, 0.08, 0.18, 0.25, 0.35, 0.45, 0.55, 0.65,
0.75, 0.85, 0.9, 1):

| Let go at | Settles at |
|---|---|
| 0.669 | 0.65 |
| 0.798 | 0.75 |
| 0.928 | 0.9 |
| 0.731 | 0.75 |
| 0.511 | 0.55 |

## IDA references

| Function | Address | What is there |
|---|---|---|
| `cControlContainer::IncreaseControlStart` / `IncreaseControlStop` | 0x180bac560 / 0x180bac640 | vtable +208 / +216; start copies the maximum into the target and raises the flag, stop calls `StopControl` |
| `cControlContainer::DecreaseControlStart` / `DecreaseControlStop` | 0x180bac710 / 0x180bac7f0 | vtable +224 / +232; the same with the minimum |
| `cControlContainer::ToggleControl` | 0x180bac8c0 | vtable +240, rule 11a |
| `cControlContainer::cChildControl::SetTarget` | 0x180bb2510 | target = value, flag raised |
| `cControlContainer::cChildControl::Advance`, `StepLever` | 0x180bb2720, 0x180bb30a0 | value steps towards the target by `s·dt` (rule 4), once per element that has the lever interface (0x18171C770) |
| container update | 0x180ba9f70 | rule 3a |
| `cEngineSimCabControls::StopControl` / `GetCurrentNotch` | 0x180c41c20 / 0x180c41c50 | stop actions, notch chooser (rules 9-11) |
| `cEngineSimController::StopControl` | 0x180c40da0 | shared by the StopGo, Intermediate and Expert controllers |
| `cControlContainer::Lua_*` | 0x180bae020 .. 0x180baec40 | the Lua functions; `GetControlTargetValue` (0x180bae470) reads the stored target, `SetControlTargetValue` (0x180bae560) writes it and raises the flag |
| `cControlContainer::cChildControl::SetValueClamped` | 0x180bb20e0 | limits, stores value and ratio, drives animations and linked controls; the setter behind `SetControlValue` |
| `cControlContainer::UpdateControls` | 0x180ba9f70 | the container's per-frame update (rule 3a) |
| `cControlContainer::SetFromJumperCable` / `::cJumperControls::Visit` | 0x180baf630 / 0x180bb3cd0 | `ApplyToConsist` copy |
| `ResolveActionControl` | 0x180f03380 | The HUD's gamepad handlers only (`kWin::cHUDControls::vf1_o328` 0x180efcf60, `vf2_o328` 0x180efd7e0); the mouse uses `ResolveVirtualControlName`: `Regulator` becomes `VirtualThrottle` / `ThrottleAndBrake`, `TrainBrakeControl` becomes `VirtualBrake` / `M8Brake` / `EngineBrakeControl` ... by `HUDControlID` 104 / 105 / 106. Mapper keys do not pass through it. |
| `GetRegulatorFraction` | 0x180bec980 | physics: `Regulator` value over its maximum, else the `CombinedThrottleBrake` notch state (see "Power the physics reads") |
| `cEngineSimBrakeControl::getCombinedThrottleFraction` | 0x180bfa0b0 | `1 - within` when the combined control's notch is `Throttle`, else 0 |
| `cEngineSimBrakeControl::setCombinedThrottleBrakeValue` | 0x180bf9e70 | asks for power `t`: notch `Throttle`, position `1 - t` (asserts 0 ≤ t ≤ 1) |
| `cEngineSimCabControls::GetNotchState` / `SetCurrentNotch` | 0x180c422a0 / 0x180c42510 | value ⇄ (notch identifier, position in the notch) |
| `cEngineSimCabControls::FindIrregularNotchedElement` | 0x180c42b00 | the first irregular notched element of the control, any difficulty |
| `kWin::cHUDControls::sendMessage` | 0x180efa2d0 | the mouse on the HUD's sliders and buttons (see "The HUD") |
| `kWin::cMultiStateButton::sendMessage`, `SetState` | 0x1807ee3e0, 0x1807ee490 | a click; sends message 0x4024 with the state |
| `ResolveVirtualControlName` | 0x180efdfb0 | which control a HUD item shows and moves |
| HUD control names | 0x1816B3710 | indexed by `HUDControlID`: 100 `Reverser`, 101 `Regulator`, 102 `ThrottleAndBrake`, 104 `TrainBrakeControl`, 105 `EngineBrakeControl`, 106 `DynamicBrake`, 107 `EmergencyBrake`, 111 `Horn`, 112 `Bell`, 113 `Wipers`, 114 `Sander`, 115 `Headlights` ... 159 |

## The HUD
*Static* (IDA). The mouse on the driver's HUD; the readouts look their control up the same way (`cHUDControls::Update` 0x180eff7d0).
1. The control's name is replaced by the first of these the vehicle has: `Regulator` by `VirtualThrottle`; `TrainBrakeControl` by `VirtualBrake`, then `M8Brake`; `Reverser` by `UserVirtualReverser` (not `VirtualReverser`); any other `X` by `VirtualX`.
2. A locked control ignores the mouse.
3. Dragging a slider sets both the target and the value to the place between minimum and maximum. The movement flag is raised, so scripts hear of it through `OnControlValueChange`; a drag in the cab (cab-input.md) does not do that.
4. Letting go calls `IncreaseControlStop`: the lever settles as when its key is let go (rules 9 to 11).
5. Buttons set the target to the maximum or the minimum. The horn is a push button: maximum while held.
6. The lights button is a multi-state button (`kWin::cMultiStateButton`), one picture per state. A click shows the next
   picture, the first after the last, and sets the control's target to the picture's number (0, 1, 2), whatever the
   control's range. When that is lower than the target was, `cChildControl` slot 4 is called too (not identified). The
   button counts its own clicks; no update of its picture from the control was found.

## ApplyToConsist
Settings: a control value in the vehicle blueprint (`cControlValue`, bool at +168, serialised as `ApplyToConsist`).
*Static* (IDA):
1. On every consist update (`cConsist::vf72`, 0x180c1de30, the per-frame consist tick that also raises the signal-passed-at-danger messages), when the consist has a driver/follower, each vehicle other than the cab vehicle gets `cControlContainer::SetFromJumperCable` (0x180baf630) with the cab vehicle (the one set by `cConsist::MovedToCab`, fields +400 / +408) as the source.
2. For every control of the source that has `ApplyToConsist` set (visitor `cJumperControls::Visit`, 0x180bb3cd0), the receiver's control with the same name gets the source's current *value* through `SetValueClamped` (so limited to the receiver's own min..max). Target and movement flag are not touched, and no `OnControlValueChange` is raised on the receiver. It is a plain copy every tick, not only on change.
3. The copy does not negate anything. A flipped vehicle's `Reverser` is handled where the physics reads the direction (physics.md, "d"), not in the copy.
4. A control that has the flag but whose name does not exist on the receiver is skipped.
5. Controls without the flag (the common case) are not copied.
Wherever `IncreaseControlStart/Stop`, `DecreaseControlStart/Stop` and `ToggleControl` return a bool, it is this flag; the caller uses it to know that the input must be mirrored.

## Input mappers
*Static* (IDA):
1. A vehicle names its mapper by the `RemapperName` inside the mapper file, not by the file's name or folder
   (`iInputMapper::FindInputMapper`, 0x180884410: visits every loaded blueprint, exact comparison, case included).
   The AP Class 317 asks for `317_AP`, which is in `317.bin`; the RSC Class 66 for `class66_expert`, in
   `class66_mapper_expert.bin`; the BR 52 for `BR52_StopGo`, in its `Simulation` folder.
   - Packs are visited by provider, then product, ignoring case (0x180812680); the vehicle's own pack has no priority.
     So the `365_AP` of a loaded pack wins over that of `RSC\ECMLS` if its provider sorts before `RSC`.
   - In a pack the order is that of loading (`cBlueprintSet::vf8`, 0x18082e7e0): `*.sbn`, `PreLoad`, `TemplateRoutes`,
     `TemplateConsists` (0x18082e9d0), then the whole folder at any depth as Windows lists it (`loadDirectory`,
     0x180831030). `Default_Expert.bin` thus wins over `US_Expert.bin`, which also calls itself `Default_Expert`.
   - The first match wins, except that every later pack still shows its first blueprint, which replaces the match if it
     is a mapper with the name (visitor 0x180884de0; the library's loop 0x18080f9d0 ignores the answer to stop).
   - A pack is loaded whole once the route (`cRouteProperties::vf42`, 0x180c5a310) or scenario
     (`cScenarioProperties::vf85`, 0x180cf1e40) lists it, or something from it is placed (0x1806fbbf0; bogies
     0x180c09e20). `Kuju\RailSimulatorCore` is loaded from the start, and of the other packs the three folders above.
2. `<name>_<language>` is tried first, then `<name>`. The language is the first two letters of what `GetLanguage` of
   `LocalisedStrings64.dll` returns, `en` unless set; no installed mapper has such a name.
   A vehicle that names none for the player's level gets `Default_StopGo`, `Default_Intermediate` or `Default_Expert`
   (`getInputMapperName`, 0x180d997f0), as the stock Class 47 does.
3. An entry fires when its device, button state (down or up), button and modifiers all match (`cInputMapper::vf7`,
   0x180884940). The modifiers are those held at that moment, for a release as for a press: a button that springs
   back with `ButtonUp` + `DecreaseControlStart` on Shift+P needs Shift still held.

4. Keys follow the keyboard layout: the window procedure turns each key message's Windows virtual-key code into the key
   code that mappers use (`cInputModule::GetDIKeyCode` 0x1806dd340, called from `Window_QueueInputMessage` 0x1805d5f90),
   so `Key_Z` is the key that types Z, also on a German keyboard. Numpad digits count as the number keys.

## Wheelslip
*Static* (IDA). `cConsist::SyncGeometriesToPhysicsConsist` sets each vehicle's `Wheelslip` control from its axles' slip,
starting at 1: 1 means no slip.

## Power the physics reads
*Static* (IDA, `GetRegulatorFraction` 0x180bec980 and the functions around it). The engine never splits
`ThrottleAndBrake`; only a vehicle's script does (the Class 166 and 375 write `Regulator` and `TrainBrakeControl`).

1. If the vehicle has a control `Regulator`: power = value / maximum, or 0 if the value or the maximum is not above 0
   (the minimum is ignored).
2. Else, if it has a control `CombinedThrottleBrake` (named by input mappers of vehicles such as the HST and the
   Class 101; not in any loose blueprint): its state is a notch identifier and a position `p` in 0..1 inside the notch.
   Power = `1 - p` when the identifier is `Throttle`, else 0.
3. Else 0. A vehicle with only `ThrottleAndBrake` and no script has no power.

Notch state: the control's first irregular notched element (whatever its difficulty) lists notches with an
`Identifier` and a start `Value`, in ascending order. A value `v` is in notch `i` when `start_i ≤ v < start_(i+1)`;
the last notch runs to the control's maximum. `p = (v - start_i) / (end_i - start_i)`. A value below the first start
reads as the last notch with `p` worked out from it. Setting a state sets the *target* to
`start_i + p · (end_i - start_i)`. Asking for power `t` sets state (`Throttle`, `1 - t`).

Notch identifiers the brake control knows (index: name): 0 Direct, 1 MaxQuickRelease, 2 HoldLapped, 3 Hold,
4 SelfLapped, 5 NeutralHandleOff, 6 MinimalReduction, 7 FullService, 8 Suppression, 9 Emergency,
10 GraduatedQuickRelease, 11 Release, 12 ReleaseLapped, 13 EPApply, 14 EPHold, 15 Running, 16 GraduatedSelfLap,
17 Apply, 18 ContinuousService, 19 GraduatedSelfLapLimited, 20 GraduatedSelfLapLimitedHolding,
21 GraduatedSelfLapLimitedKeepPressure, 22 Throttle. (`cEngineSimBrakeControl::getBrakeStateFromIdentifier`, 0x180bf9670.)
The brake side of a combined lever (the brake control's use of these, 0x180bfa210) is not worked out.

## Open questions
- Analogue input (joystick, RailDriver): how `AnalogInputSensitivity` is used. Mouse input is in [cab-input.md](cab-input.md).
- How controls without a cab element (such as `RPM`) get their default.
- A target outside the limits: does the movement ever end? (`cControlContainer::cChildControl::Advance`, 0x180bb2720: the value steps by `s·dt` towards the stored target, and the movement ends when the next step would pass it or `s` is 0; the target is not limited there, so a target beyond the range moves the value beyond the range unless the setter limits it. Not confirmed which.)

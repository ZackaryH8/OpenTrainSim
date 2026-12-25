# Script lifecycle

Status: draft
Related Lua API: [Initialise](lua-api/Initialise.md), [Update](lua-api/Update.md), [BeginUpdate](lua-api/BeginUpdate.md), [EndUpdate](lua-api/EndUpdate.md), [OnControlValueChange](lua-api/OnControlValueChange.md), [Setup](lua-api/Setup.md)
Evidence: three captures from the running game, `capture-20261218-215242` (A: busy scenario, about 26 updates/s), `capture-20261218-220015` (B: Class 166, about 65 updates/s) and `capture-20261218-220446` (C: as B, with pauses and a resumed save). Commands: `tq summary`, `tq order` (also with `--script`), `tq args`, `tq track`. Points marked *static* come from static analysis only.

## Purpose
When the game loads a script, which of its functions it calls, in what order, and with
what arguments.

## Inputs
| Input | Units | Range | Source |
|---|---|---|---|
| Frame time | seconds | 0.0039 to 0.0667 seen | passed to `Update` |
| Control change | name, index, value | index always 0; values 0 to 1 seen | passed to `OnControlValueChange` |

## Outputs
| Output | Units | Range | Consumer |
|---|---|---|---|
| Result of `Initialise` | - | nil from every script seen | none known |

## Behaviour
1. Every script instance has its own Lua state. Two vehicles that use the same file are two
   separate scripts.
2. Scripts are loaded one at a time. Each is loaded, its top level runs, and its
   `Initialise` runs straight away, before the next script loads.
3. A callback the script does not define is skipped without an error.
4. `Update` is not automatic for ordinary scripts. A script asks for it by calling
   `BeginUpdate`, usually in `Initialise`, and stops it with `EndUpdate`.
5. Once loading has finished, each frame has one update pass. It calls `Update` once for
   each registered script. A script joins the end of the list when it calls `BeginUpdate`;
   calling it again while on the list changes nothing (*static*). The order is the same from
   one frame to the next, but it is not always the order of registration: a script
   taken off the list and added again goes to the end (*static*). Guess: the game sometimes does
   this itself. In B the three
   vehicles updated in the order they registered (1, 2, 3); in C, the same train updated
   1, 3, 2. Scripts must not rely on the order.
6. `EndUpdate` during a pass takes effect after that pass. In both captures most signal
   scripts call `BeginUpdate` while loading, get one `Update`, and call `EndUpdate` in it.
   (B: 1,053 scripts in the first pass, 1,050 of them stopped, 3 engine scripts left.)
7. `Update` gets one argument, the time step `dt = min(t, 1/15)`, where `t` is the time
   since the previous frame in seconds. After a 356 ms frame, `dt` was 0.0667. The time
   over the limit is lost, so script time runs slow when the frame rate is below 15.
8. `OnControlValueChange(name, index, value)` is called once per changed control, with the
   new value. It runs outside the update pass: in a typical frame, `Update` comes first.
9. A moving lever gives a call on every frame in which the value changes, not one call when it stops.
10. The value passed is a proposal: the script has to apply it (see
    [controls](controls.md), rule 6). A script may set a control inside `OnControlValueChange`. The Class 166 script does so
    on every call, and this did not cause another call from within the first.
11. The engine simulation script is separate from the engine script and works differently:
    `Setup` runs once straight after loading, `Initialise` is looked up but was not defined, and
    `Update` runs once per frame without `BeginUpdate`, outside the update pass.
12. Every script's Lua state is closed on leaving the scenario. No callback announces it.
13. While the game is paused, no script gets `Update` or `OnControlValueChange`, and neither
    does the engine simulation. They are not called with `dt` = 0; they are not called at all.
14. Time spent paused is not passed on. The first `dt` after a pause is at most the usual 1/15 s.
15. Resuming a save starts from nothing: every script is closed, every script is
    loaded again into a new Lua state, and `Initialise` runs again (C: 2,028 scripts closed, 2,028
    loaded). Lua variables are lost unless the script saves them by some other means.
16. After a resume, the saved control values are reported through `OnControlValueChange`
    *before* the first `Update` (C: 0.8 s before). In a fresh start the first reports come after it.

17. **Errors** (IDA, Q20; messages go to the game's trace log only, never on screen):
    - Top level of the file: `cScriptState::LoadScript` (0x180d0c530) runs the chunk with `lua_pcall`. On an error it keeps the message and returns false; `cScriptInstance::Create` returns false and `cScriptManager::CreateScriptInstance` (0x180d02f50) destroys the instance, so **no script exists**: no `Initialise`, no `Update`. `cScriptComponent::preSetup` (0x180d08aa0) traces "Error creating instance of script <name>".
    - `Initialise`: absent is fine (`cScriptState::CallInitialise`, 0x180d0d390, returns true). An error inside it makes `ExecuteFunction` (0x180d0cdf0) trace `error in "<script>" running function : <lua message>` and return false; `cScriptComponent::RunInitialise` (0x180d095f0) traces "Error calling Initialise function" and returns true anyway, so the script stays loaded and later callbacks run.
    - Any other callback (`Update`, `OnControlValueChange`...): the same `ExecuteFunction` trace; the script stays. A failing `OnControlValueChange` makes the game apply the value itself (controls rule 7).

## Timing
- Order for an engine: load, `Initialise`, first `Update`, then the first
  `OnControlValueChange` calls.
- The game is always in one of these states (the number is the argument of `ScriptTick`).
  Scripts update only in state 32; *static*: also in 128, which was never seen.

  | State | When |
  |---|---|
  | 1, 2 | Starting up, then the menu (guess: which is which) |
  | 4, 8, 16 | Stages of loading, in this order |
  | 32 | Running |
  | 256 | Paused |
  | 1024 | Closing the game |

- In a fresh start, each control is reported once with its starting value, about one frame
  after the first `Update` (19 controls for the Class 166).
- `OnSignalMessage` can arrive before a signal's first `Update`.

## Edge cases
- The first `Update` has a small `dt` (0.0039 to 0.0098 in B and C), not the loading time.
- The second frame is long (in B 356 ms), so its `dt` was at the limit in B and C.
- Some controls change a little on every frame without any input: `SimpleThrottle` moves by about
  0.001. An engine must not assume that a change means that the player did something.

## Scenario scripts
From `luaapi-scenario-20261219` (one tutorial):
- The scenario script was loaded twice: the first state was closed about 0.2 s after loading, and a second one ran
  until the drive ended. Code at the top level of the script therefore ran twice.
- The game looked up `Initialise` at loading (this script has none, which did no harm), `OnEvent` at the first event, and
  `TestCondition` only when a condition check began.
- `TestCondition` runs once per tick until it returns a value other than 0.

**SysCall targets** (IDA, Q73): the scenario script is an ordinary script component made by `cScriptComponent::preSetup`. `cScenarioProperties::ResolveSysCallTarget` (0x180cf1930) resolves a target name in this order: (1) the scenario's registry of named objects (a name-keyed map in `cScenarioProperties` at +864, filled by `cScenarioProperties::vf87`, 0x180cf13e0; the object is looked up through the scenery manager); (2) the literal `PlayerEngine`, the vehicle the player's consist is driving; (3) a vehicle by running number through the consist manager. So other objects of the scenario that carry a registered name are known to `SysCall`. Why the trace shows two loads is not found: nothing in the scenario script path loads twice (the single loader is `preSetup`), so the first state is probably a different pass (a preview or editor load) and the engine may load it once.

**What raises `OnEvent`** (static): the player's instructions in `Scenario.bin` name a `SuccessEvent`. A
`cTriggerInstruction` notes the time on its first update (`StartTime`, 0 meaning not yet) and completes once the
time exceeds that by `SecondsDelay` (`cTriggerInstruction::vf32`, 0x1808cd800). Tutorials start with a run of
these. Not checked: that only the current instruction of the list is updated (their delays read that way).

**Stops**: a `cStopAtDestinations` target with `MinSpeed` above 0 is passed, not stopped at (tutorial "look out"
points have 1, career speed checks 20 to 80); `Waypoint` targets are passed too. From the data only.

**The player's train** is the consist whose driver has `PlayerDriver`. Its `DriverEngineIndex` counts the
consist's engines, not its vehicles (agrees with the front-end driver list's `LocoBP` in all 25 installed
scripted scenarios with a placed train). Its `FrontFollower` is at the front of `RailVehicles[0]`.

## Open questions
- Restarting a scenario: the same as resuming? C contains only one reload, a resume.
- What makes the game move a script to the end of the update list?
- Does `dt` follow the simulation speed-up setting?
- Is index ever anything but 0 in `OnControlValueChange`?
- Camera callbacks: selecting camera 2 called nothing, but this train's scripts may not
  have any.

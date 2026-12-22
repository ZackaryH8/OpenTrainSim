# Signalling

Status: draft
Related Lua API: [SendSignalMessage](lua-api/SendSignalMessage.md), [OnSignalMessage](lua-api/OnSignalMessage.md),
[GetNextSignalState](lua-api/GetNextSignalState.md), [GetNextDistantState](lua-api/GetNextDistantState.md),
[GetConnectedLink](lua-api/GetConnectedLink.md), [GetControlMode](lua-api/GetControlMode.md),
[OnControlModeChange](lua-api/OnControlModeChange.md), [OnCustomSignalMessage](lua-api/OnCustomSignalMessage.md),
[SetSignalState](lua-api/SetSignalState.md)
Evidence: IDA (GameManagerVC64.dll, read 2026-12-22) and one capture, `traces/signalling-quickdrive-gwml-20261222.otst`
(Quick Drive, Class 166 alone, Great Western Mainline, Oxford towards Radley, 400 s, 2021 signal scripts; `tq summary`,
`tq args`), plus the route's `Networks/Tracks.bin` and a signal head blueprint (`serz dump`). Rules marked **seen** were observed in it; the rest are "read in IDA, not seen running".

## Purpose

A signal is a script (`Initialise`, `Update`, `OnSignalMessage`, ...) on a track-side object. The game does **not** decide
aspects. It tells the script what happens near it (a junction moved, a train arrived or left, a neighbour sent a message),
and the script answers with `SetSignalState`, and with messages to the next signal along the track. The C++ side supplies:
the signal's links on the track, the walk along the track from a link to the next signal, the delivery of messages, the
occupation messages from trains, and the lookup of state from the script when another signal or a train asks.

So the engine needs three things: the link table of each signal, a track walk that finds "the next signal link", and the
event/message plumbing below. Aspects and routes are all script logic.

## Object model

| Thing | Class | Role |
|---|---|---|
| Signal component | `Network::cSignalComponent` | One per signal object. Owns the links, the script, the current control mode, the aspect-limiting speed and a free text `ClientData`. A global set holds every live one (`0x1823B7B78`). |
| Signal link | `Network::cSignalProperty` | One per link, attached to a position on the track (a ribbon property). Knows its owner, **link index**, and **facing** (1 or 2). All its virtuals forward to the owner (`GetSignalComponent`). Also an `iSignal`. |
| Link record | 24-byte entries at component `+72..+80` | Data for links 1..N-1 (see below). Link 0 has no record. |
| Link finder | `Network::cSignalLinkFinder` | Property enumerator: finds the one link of a given signal component and link index. Used to turn a (signal, link index) pair back into the property on the track. |
| Initialiser | `Network::cNetwork::cSignalInitialiser` | Node enumerator run once: every junction node sends its initial junction message (2, `"0"`) to the neighbouring signals (`cTrackNode::SendJunctionChangeMessage(0)`). |
| Blueprint | `cSignalBlueprint`, `cSignalComponentBlueprint` | Static data: link count, junction type, initial control mode. |
| Save | `Network::cSignalComponent::cSignalSave` | `CurrentControlMode`, `ClientData`, `AspectLimitingSpeed`, `LinkData`, `ApproachControl`, `SpeedLimit` fields (reflection names). |

### Data: blueprint and route

Blueprint (`cSignalComponentBlueprint`, seen in `serz dump`): `NumberOfTrackLinks` (N), `Stopping` (bool),
`JunctionSignalType`, `ControlMode`; at `+8, +12, +16, +20` of the loaded data.

Route (`Networks/Tracks.bin`):

- Each placed link is a ribbon property `Network-cSignalProperty` on a track ribbon: `Entity` (the signal), `_offset`
  (position along the ribbon), `PointDirectionType` (`e1Way` in every one), `_direction` (`forwards`/`backwards`: the
  facing) and `Index` (link index).
- Each signal's `Network-cSignalComponent` holds `ClientData`, `Area`, `Number`, `AspectLimitingSpeed` (uint32),
  `CurrentControlMode`, `Save`, and `LinkData`: one `Network-cLinkData` per extra link.
- In the Great Western route: 2021 components and 3010 link properties = 2021 with index 0, plus 989 others (indices 1..8),
  and exactly 989 `cLinkData` entries. Not every link the blueprint allows is placed.

### Link indices and link records

- `GetLinkCount` = N from the blueprint, placed or not. **Link 0** is the signal's head; links 1..N-1 are the extra ones.
- Records exist for links 1..N-1 (record `k-1` is link `k`), 24 bytes each. If the loaded list does not have `N-1`
  entries it is rebuilt with `N-1` empty ones plus what was there (`vf7_o8`, `vf1_o16`; the exact merge is not read).

| Offset | `cLinkData` field | Used by |
|---|---|---|
| +0 | `Indicator`, string | `GetLinkFeatherChar`: first character, or 0 when empty |
| +8 | `ApproachControl`, enum (`eNone` = 0 is the only value in the route) | `GetLinkApproachControl` |
| +12 | `SpeedLimit`, int32 (unit not read) | `GetLinkSpeedLimit`; 0 is reported as -1 |
| +16 | `LimitToYellow`, bool | `GetLinkLimitedToYellow` |

  An index outside `1..N-1` gives the default: approach control 0, limited-to-yellow false, feather 0 (and speed limit -1
  from the record path). `GetLinkCount`, `GetControlMode` and `GetJunctionType` return no value at all when the
  component has no blueprint data. In the Great Western route all 989 records are empty defaults.
- **Facing** (`+104` of the property, 1 or 2) comes from `_direction`. The **link index** (`+108`) is `Index`.

### Enumerations (verified from the enum tables at `0x181620568`)

| JunctionType (`GetJunctionType`, blueprint `JunctionSignalType`) | Value |
|---|---|
| None | 0 |
| Feathered | 1 |
| Theatre | 2 |
| Speed | 3 |

| ControlMode (`GetControlMode`, blueprint `ControlMode`) | Value |
|---|---|
| Automatic | 0 |
| Controlled | 1 |
| ControlledCallOn | 2 |

The game's data also names the lamp states the scripts set (`SignalRed`, `SignalAmber`, `SignalGreen`, `SignalFailed`,
`SignalAuto*`, `SignalCtrl*`, `SignalCallOn*`; strings at `0x181264C48..0x181264DA0`) but those are the visuals of the
signal model, set by the script through `SetSignalState`, not interpreted by the signalling code.

## Control mode

- `GetControlMode()` = the blueprint's initial mode. `GetCurrentControlMode()` = the component's live value (`+156`).
  They differ once the mode has changed at run time.
- On a change, `NotifyControlModeChange(mode)` clears the cached state (`+156 = 0` after calling a virtual that updates the
  link state) and calls the script's `OnControlModeChange(mode)` (once, if the script has that function).
- `SetInitialControlMode(mode)` does the same at load: it only acts when the blueprint has a control mode; it clears
  `+156`, calls `OnControlModeChange(mode)`, then (when a scheduler value reads 128) tells a database service about the
  signal (editor/telemetry side; not understood and not needed).
- Saving stores the current mode and strings in `cSignalSave`; loading with `a3 == 0` ("resume") calls `SetInitialControlMode`
  with the saved mode, so the script sees `OnControlModeChange(saved mode)` right after resume.

## Seen in the capture

- Load: every one of the 2021 signal scripts got `OnSignalMessage(0, "", 1, 0)`, all within 0.7 s, after the first junction
  messages (2) had already started. Junction messages arrive both before and after message 0.
- `SendSignalMessage` `(false, false)` came from extra link indices below `GetLinkCount`, the same number for each index of a
  signal shape: consistent with links that are not placed (inference).
- `SendSignalMessage`: 4591 sends found a signal and each delivered exactly one nested `OnSignalMessage` with the same
  number and string and the direction negated (both directions; only `link = 1` occurred). Sends nest (depth up to 18).
  768 found nothing: 571 returned `(false, true)` (end of track) and 197 `(false, false)`.
- `GetConnectedLink(argument, 1, 0)`: returned -1 or a link index 1..5. The scripts pass a number as `argument`
  (`"10"` .. `"55"`), which the game ignores.
- `GetNextSignalState("", 1, 1, 0)` (from TPWS/AWS scripts): 4 calls, all 0. The `GetSignalState` calls it makes are not
  seen by the hook, so the link-0 rule is still unconfirmed.
- `SendConsistMessage(11 or 12, "clear")`: Lua order is (message, argument). No `OnCustomSignalMessage` followed.
- `OnEnter`, `OnExit`, `On*Pass*wards`, `OnApproachControl`: no script even had them looked up. `OnConsistPass` is
  called (below).

## Track walk (`FindSignal`, `cSignalProperty::vf20`)

Everything that needs "the next signal" uses one walk. Inputs: the start link property, a walk **direction** (`> 0` forward,
`<= 0` backward), a **facing** flag and a mode flag. Outputs: the found signal property (or none) and an
**end-of-track** flag (set when the walk ran out of track).

1. Start at the property's position. The facing to look for is the property's facing; for a backward walk it is the other
   one (1 <-> 2).
2. Step along the track ribbon, edge by edge, asking an enumerator (`cSignalProperty::FindSignal`, a local class holding the
   start property) to inspect the properties on each edge. Nothing counts until the start link itself has been passed, and
   meeting the start link a second time (a loop) ends the walk. A candidate is taken when its facing matches the start's
   facing (facing flag set) or differs from it (flag clear), and, if the **skip-own** flag is set, it belongs to another
   signal.
3. At junctions follow the way the junction is set; when a step crosses into an edge that runs the other way, flip the
   facing being looked for (and invert the facing flag).
4. The first matching signal property ends the walk and is returned. Running out of track returns none with the
   end-of-track flag set.

Skip-own by caller: `GetNextSignalState`/`GetNextDistantState` set it; `SendSignalMessage` and `GetConnectedLink` do not.
So **a sent message can reach another link of the sender's own signal** (**seen**: 69 of 4591 deliveries).

## Lua calls

The Lua argument reading is a stream read from the top of the stack, so the C++ reads arguments last-to-first. Lua order is
as documented.

### `SendSignalMessage(message, argument, direction, link, index)` -> found, endOfTrack

1. Find the own link whose link index equals `index`.
2. Walk from it (see above) with walk direction `direction` and facing flag `link == 1`.
3. If a signal is found and `message >= 0`: deliver now, inside the call:
   `OnSignalMessage(message, argument, direction', receivingLinkIndex)` where `receivingLinkIndex` is the found link's index.
   The direction handed over is the **negation** of the sender's direction (the receiver sees it coming from the other
   side), except when `link < 0` (the target faces the other way): then the original direction is kept.
4. Returns `found` (true when a signal was reached, even for `message < 0`, which delivers nothing, so negative messages
   are a pure probe) and the end-of-track flag. The whole walk is behind a global flag (`0x18167CE78`, not identified);
   with it clear nothing is sent and `found` is false.
- Delivery is synchronous and re-entrant: the receiver's `OnSignalMessage` runs, and may itself send, before the sender's
  call returns.
- `"DoNotForward"` in `argument` is just a string. The game never reads it; the script decides about forwarding.

### `GetNextSignalState(argument, direction, link, index)` and `GetNextDistantState(...)`

1. Find the own link with that index and start the walk (mode flag 1, facing flag `link != 0`).
2. Consider each signal property found. Only a property with **link index 0** counts; anything else is stepped over.
3. Ask its script: `GetNextSignalState` calls the script's `GetSignalState()`, `GetNextDistantState` calls
   `GetDistantState()`. A script that lacks the function (or fails) answers -1.
4. -1 means "this one has no opinion": continue the walk from there. Any other value is returned.
5. The walk stops with the answer **0** when no signal is found, the track ends, or it comes back to a property it has
   already visited (loop guard). So 0 ("Go") is the result for no signal ahead.

### `GetConnectedLink(argument, direction, index)` -> link index or -1

Only `index` is used. Walks forward (direction 1) from the link with that index and returns the link index of the first
signal property found **that belongs to the same signal**; -1 when the walk ends first. Signals found in between that belong
to another signal are stepped over.

### `GetTrackSpeedLimit(index)`, `GetLinkSpeedLimit(index)`

`GetLinkSpeedLimit` for links 1..N-1 returns the record's speed (0 -> -1). Its handling of link 0 and the unknown index
goes through the track speed-limit service (`iface 0x18171D200`, its virtual at `+24`) at the link's position.
`GetTrackSpeedLimit(index)` always asks the track service at that link's position and returns a single number.
(The fields the service returns are not decoded; see [track.md](track.md) for the speed-limit model.)

### Other getters (all read in IDA, trivial)

| Call | Result |
|---|---|
| `GetLinkCount` | blueprint link count `N`; no result when there is no blueprint data |
| `GetControlMode` | blueprint initial control mode |
| `GetCurrentControlMode` | live control mode |
| `GetJunctionType` | blueprint junction type |
| `GetAspectLimitingSpeed` | component `+152` (unit presumably m/s; who writes it and its initial value are not read) |
| `GetClientData` | component string at `+128` (also saved) |
| `GetConsistSpeed` | speed of the consist the signal is currently handling, from the consist manager's current consist |
| `GetConsistType` | type code of that consist (via the consist manager) |
| `GetId` | the signal's id string |
| `SendConsistMessage(message, argument)` | asks the consist manager's current consist (the one the signal is handling) to deliver the message; an engine script receives `OnCustomSignalMessage(text)` (`cEngine::vf15`). Returns nothing. The route from the manager's virtual at `+624` to `cEngine::vf15` is not traced. |

`GetSignalState` is the *script's* function: the game calls it (`ScriptGetSignalState`, default -1 when the script has
none) from the walks above and from the lamp/map code; it is not a Lua API the script calls.

## Message numbers

All come out as `OnSignalMessage(message, parameter, direction, linkIndex)` on the receiving signal script. Names are the
DTG SDK names; each number and sender below is read in IDA.

| # | Name (SDK) | Sent by | Parameter | Direction | Link |
|---|---|---|---|---|---|
| 0 | RESET_SIGNAL_STATE | `SendResetToAllSignals` (network manager, to **every** signal) | "" | 1 | 0 |
| 1 | INITIALISE_SIGNAL_TO_BLOCKED | consist walk `cConsist::vf111` | "" | 1 | link index of each signal link covered |
| 2 | JN_STATE_CHANGE | `Network::cTrackNode::vf7_o56`, per signal link next to the node | `"1"` or `"0"` (**seen**; `"1"` = the node's state flag set, read as diverging) | 1 | the signal link's index |
| 3 | INITIALISE_TO_PREPARED | consist walk `cConsist::vf111` (second half) | "" | -1 | link index |
| 4 | REQUEST_TO_PASS | `cConsist::vf130`, when the player approves passing a signal at danger | "" | 1 | the link index |
| 10 | OCCUPATION_INCREMENT | `cConsist::vf89`, consist placed or coupling changed | "" or `"DoNotForward"` | 1 | link index |
| 11 | OCCUPATION_DECREMENT | `cConsist::vf90`, consist removed or coupling changed (not seen) | "" or `"DoNotForward"` | 1 | link index |
| other | script-defined | `SendSignalMessage` from any signal script | script's own | see above | see above |

The numbers and the senders are IDA facts. The mapping of 0, 1 and 3 to the SDK names is by the documented SDK list and is
not confirmed. The names come from memory of the SDK, not from a document checked in this pass.

**10 and 11 are about trains appearing and disappearing, not moving.** `vf89` (10) is called when a consist is created,
spawned (`cScenarioManager::placeConsistAtSpawn`) or coupled/uncoupled (`cConsistManager`), `vf90` (11) before
coupling/uncoupling or removal (from the callers found in IDA). `vf111` (1 and 3) is called by the consist manager
(`vf62`).

**Which links (`vf89`, `vf111`, same shape).** Two walks, one outward from each end of the consist. Each visits signal
links of one facing in turn: a link closer to the far end than the consist's length (under the train) gets `"DoNotForward"`
and the walk goes on; the first link farther than that gets `""` and the walk ends (also ends at distance 0 or when no
link is left). Messages 10 and 1 use facing 2 and direction 1; message 3 uses facing 1 and direction -1. `vf90` sends 11
and has the same two-walk shape (not read line by line). This gives two each of 10, 1 and 3 for a train with no signal
under it, as **seen**.

**Seen:** besides 0 and 2, the game itself sent only six messages, all at load for the player's train: 10 (links 0 and 1),
1 (links 0 and 1) and 3 (two, link 0). **No 10 or 11 came from the game while the train moved**, so moving-train occupancy
is not delivered that way here: the scripts react to `OnConsistPass` and send their own messages from inside it
(numbers 11 to 64 seen). `cConsist::vf111`
(messages 1 and 3) is skipped with the command line option `-DisableSignals`; the check in the others is not read.

## Next restrictive signal (`cConsist::FindNextRestrictiveSignal`)

A walk ahead of the train, up to the given distance. The first signal link counts when all of: its distance is more than
0.01 m ahead; link index 0; the signal is `Stopping`; its script's `GetSignalState()` is 1 or 2; and it faces the
required way. Running past the distance limit ends the search, reporting the limit. So the state values are 0 = clear,
1 = warning, 2 = stop (`cSignalProperty::vf10` is `Stopping and state in {1, 2}`).

## Events on a signal's track links (`cPropertyContainerComponent::vf12`)

The generic property event dispatcher calls these script functions on the owner of the property, with codes:

| Code | Script function | Args |
|---|---|---|
| 1 | `OnFrontPassForwards` | none |
| 2 | `OnRearPassForwards` | none |
| 3 | `OnFrontPassBackwards` | none |
| 4 | `OnRearPassBackwards` | none |
| 5 | `OnEnter` | none |
| 6 | `OnExit` | none |
| 7 | `OnApproachControl` | none |
| 8 | `OnConsistPass` | `prevFrontDist, prevBackDist, frontDist, backDist, linkIndex` (four floats then the link index; the dispatcher also checks the sign of the index and branches, not read) |

**`OnConsistPass` (seen, 424086 calls, 34 scripts).**

- The four numbers are signed distances in metres along the track from the link to the consist's two ends; positive =
  the link is still ahead. `front - back` is minus the consist length (-70.07 for the 3-car 166).
- `prevFrontDist, prevBackDist` are exactly the current values of the previous call for that link.
- Called every frame (median 12.4 ms, like `Update`), also when the train is standing, while the link is within about
  1320 m of the consist, both ahead and behind.
- A pass is detected by the script from the change of sign. `linkIndex` 0..3 seen.

Skipped with `-DisableSignals`. The engine notes (E18) say the game never calls the first seven; this dispatcher is where
they would come from, and **who calls it for which property types is not yet read** (Open questions).

## Timing

- Initial: `Initialise`, then `Update`, as in [script-lifecycle.md](script-lifecycle.md), which notes that
  `OnSignalMessage` can arrive before a signal's first `Update`. When the initialiser pass runs relative to that is not read.
- The reset message 0 reaches every signal at load (**seen**); the call site is not read.
- Consist messages (1, 3, 10, 11) come from the consist's own update as it moves; junction messages (2) from the node when
  its setting changes; 4 from the player's confirmation dialog.
- Message delivery is immediate; `SendSignalMessage` returns after the receiver has run.

## Edge cases

- A script without `GetSignalState` reads as -1; the walk treats the signal as transparent. A walk with no signal ahead
  answers 0.
- `SendSignalMessage` with `message < 0` is a probe.
- The loop guard in the walk is a set of visited properties; revisiting ends the walk with the default answer.
- Link indices outside `1..N-1` for the record getters fall back to defaults (above).
- `-DisableSignals` (a command line option) turns off the consist walk `cConsist::vf111` and the property event
  dispatcher.

## IDA references

IDB names are used where they exist; the `sub_` ones listed here were renamed in this pass.

| Rule | Function | Address | What is there |
|---|---|---|---|
| Walk | `Network::cSignalProperty::vf20` (FindSignal) | 0x180AEB4A0 | the track walk; local `cSignalProperty::FindSignal` enumerator |
| Link of an owner | `Network::cSignalProperty::GetSignalComponent` | 0x180AEC5A0 | cached owner lookup |
| Link index / facing | `cSignalProperty::vf4`, `vf3`, `vf19` | 0x180A98220, 0x180A94040, 0x180A94F40 | `+108` index, `+104` facing |
| Property forwards | `cSignalProperty::vf7`..`vf16` | 0x180AEB200.. | thin forwards to the component |
| Message delivery to a signal | `cSignalProperty::vf17` -> `SendScriptMessage` | 0x180AEC3E0 -> 0x180B47950 | name, message, argument, direction, link index |
| Send | `Network::cSignalComponent::Lua_SendSignalMessage` | 0x180AE61B0 | rules above |
| Next state | `Network::cSignalComponent::ScriptGetNextSignalState` | 0x180AE6A80 | state / distant walk |
| Script state | `ScriptGetSignalState`, `ScriptGetDistantState` | 0x180AE38C0, 0x180AE3B20 | call `GetSignalState`/`GetDistantState`, -1 default |
| Connected link | `FindConnectedLinkIndex` | 0x180AE4100 | same-signal forward walk |
| Link by index | `FindLinkPropertyByIndex` | 0x180AE4050 | |
| Link record | `GetLinkRecord` | 0x180AEAAC0 | `+72` vector, 24 bytes each |
| Control mode | `NotifyControlModeChange`, `SetInitialControlMode` | 0x180AE97D0, 0x180AE5C00 | `OnControlModeChange` |
| Reset all | `SendResetToAllSignals` | 0x180AE5770 | message 0 to the global set |
| Property creation | `Network::cSignalComponent::vf15` | 0x180AE33F0 | builds the `cSignalProperty` for a link; facing `(flag^1)+1`, index from component `+56` |
| Load / save | `vf7_o8`, `vf1_o16`, `vf6_o8` | 0x180AE2E20, 0x180AE31D0, 0x180AE96D0 | link records (count from blueprint, values from the route); `cSignalSave` |
| Events | `Network::cPropertyContainerComponent::vf12` | 0x180AD1400 | codes 1..8 |
| Junction message | `Network::cTrackNode::vf7_o56` | 0x180B31E10 | message 2 |
| Consist messages | `cConsist::vf89`, `vf90`, `vf111`, `vf130` | 0x180C22300, 0x180C23420, 0x180C35070, 0x180C21AE0 | messages 10, 11, 1 and 3, 4 |
| Consist script message | `cEngine::vf15` | 0x180BC9DF0 | `OnCustomSignalMessage(text)` |
| Link finder | `Network::cSignalLinkFinder::vf1` | 0x180B4DE10 | match signal component + link index |
| Initialiser | `Network::cNetwork::cSignalInitialiser::vf1` | 0x180AC36D0 | junction nodes -> `cTrackNode::vf7_o56(0)` |
| Walk filter | FindSignal visitor | 0x180AEC620 | start-seen, facing and skip-own tests |
| Restrictive signal | `cConsist::FindNextRestrictiveSignal` (IDB `cConsist::vf144`), `cConsist::RestrictiveSignalPredicate` | 0x180C2B270, 0x180C3E070 | rules above |
| Stopping flag | `Network::cSignalComponent::IsStoppingSignal` | 0x180AE3860 | blueprint `+12` |
| Consist walk step | `cConsist::FindNextSignalLink` | 0x180C37170 | next link of a facing |
| Enum tables | JunctionType, ControlMode | 0x181620568 | 24-byte rows: name pointer, value |

## Open questions

- Link-0 rule: read in IDA (branch at 0x180AE72AB) but no capture shows which link's `GetSignalState` is asked.
- `cConsist::vf90` line by line, and a capture with coupling or AI trains to see 10/11.
- What calls `Network::cManager::vf18` (message 0), and whether a scenario restart sends it again.
- Who calls `cPropertyContainerComponent::vf12`, with which property types.
- `ApproachControl` enum values other than `eNone`; unit of the link `SpeedLimit`.
- Link 0 of `GetLinkSpeedLimit` and the fields of the track speed-limit service answer.
- How `SendConsistMessage` reaches `OnCustomSignalMessage`.
- Dispatcher copies of the walkers (`cSignalFinder`) belong to G08.

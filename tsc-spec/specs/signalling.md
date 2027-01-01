# Signalling

Status: draft
Related Lua API: [SendSignalMessage](lua-api/SendSignalMessage.md), [OnSignalMessage](lua-api/OnSignalMessage.md),
[GetNextSignalState](lua-api/GetNextSignalState.md), [GetNextDistantState](lua-api/GetNextDistantState.md),
[GetConnectedLink](lua-api/GetConnectedLink.md), [GetControlMode](lua-api/GetControlMode.md),
[OnControlModeChange](lua-api/OnControlModeChange.md), [OnCustomSignalMessage](lua-api/OnCustomSignalMessage.md),
[SetSignalState](lua-api/SetSignalState.md)
Evidence: IDA (GameManagerVC64.dll, read 2026-12-22) and one capture, `traces/signalling-quickdrive-gwml-20261222.otst`
(Quick Drive, Class 166 alone, Great Western Mainline, Oxford towards Radley, 400 s, 2021 signal scripts; `tq summary`,
`tq args`), plus the route's `Networks/Tracks.bin` and a signal head blueprint (`serz dump`). Rules marked **seen** were observed in it; the rest are "read in IDA, not seen running". The engine (`tsc-engine/crates/signalling`)
runs all 2021 signal scripts of that route from these rules: signals step through red, yellow and green behind a train.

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
- **Plate text.** At load (`vf8_o8`, directly or through `WriteSignalTextTask` 0x180AE98F0), when any of the three
  strings is non-empty, `WriteSignalText` (0x180AE4FC0) writes on the signal's own scenery render: `ClientData` alone as
  the primary text when it is non-empty, else `Area` as primary and `Number` as secondary. Otherwise nothing is written,
  and the plate stays blank (see [SetText](lua-api/SetText.md): a model's text starts as empty, every digits group
  hidden). The text goes only to a renderer of the signal's own entity, never to a child blueprint's: a plate
  that is a child stays blank unless a script writes it (`Call("Child:SetText", …)`). Speed signs do the same. A speed sign (`cSpeedLimitHolder` at component `+112`) gets its primary and secondary limits as `%d` instead
  (`WriteSpeedSignText` 0x180AE5FD0, limits from `cSpeedLimitHolder::GetSpeedLimit` 0x180B4A8C0). A plain speed sign
  (`cSpeedLimitSignComponent`, holder at `+72`) does the same at load (`cSpeedLimitSignComponent::WriteSpeedSignText`
  0x180B03210). **The limits** are the track's where the sign's property stands (`cTrackRibbon::GetSpeedLimitAt`
  0x180AFBFD0, the `0x18171D200` service): the ribbon's track rule is looked up at distance 0; without one nothing is
  found and both texts are `0`. Then the first speed-limit range in the ribbon's list with
  `from - 0.0001 <= offset <= to + 0.0001` (`FindPropertyAtDistance` 0x180B1A800, `cPropertyAtDistanceQuery`) gives its
  primary and secondary values raw (either may be 0); with none, the rule's `DefaultSpeedLimit` pair does. Values are in
  the rules' unit, never converted.
- In the Great Western route: 2021 components and 3010 link properties = 2021 with index 0, plus 989 others (indices 1..8),
  and exactly 989 `cLinkData` entries. Not every link the blueprint allows is placed.
- Link `SpeedLimit` is 0 on most installed routes. Some set 15 to 75 (route `1f8f9c40…`) or 20 (`00000034-f002…`),
  and some -9 or -8 (`00000046…`, `00000090…`, `00000034-f002…`), meaning not known. AI trains ignore values of 0 or less.

### Link indices and link records

- `GetLinkCount` = N from the blueprint, placed or not. **Link 0** is the signal's head; links 1..N-1 are the extra ones.
- Records exist for links 1..N-1 (record `k-1` is link `k`), 24 bytes each. If the loaded list does not have `N-1`
  entries it is rebuilt with `N-1` empty ones plus what was there (`vf7_o8`, `vf1_o16`; the exact merge is not read).

| Offset | `cLinkData` field | Used by |
|---|---|---|
| +0 | `Indicator`, string | `GetLinkFeatherChar`: first character, or 0 when empty |
| +8 | `ApproachControl`, enum `Network::eAppControl`: `eNone` 0, `eFlash` 1, `eFromRed` 2 (table 0x18167B640). 0 is the only value in the route | `GetLinkApproachControl` (returns the number to the script and nothing else in the game reads it; the editor's signal screen shows it) |
| +12 | `SpeedLimit`, int32, returned **unchanged** (no unit conversion anywhere) | `GetLinkSpeedLimit`; 0 is reported as -1 |
| +16 | `LimitToYellow`, bool | `GetLinkLimitedToYellow` |

  An index outside `1..N-1` gives the default: approach control 0, limited-to-yellow false, feather 0 (and speed limit -1
  from the record path). `GetLinkCount`, `GetControlMode` and `GetJunctionType` return no value at all when the
  component has no blueprint data. In the Great Western route all 989 records are empty defaults.
- **Facing** (`+104` of the property, 1 or 2) comes from `_direction`. The **link index** (`+108`) is `Index`.
  `forwards` (facing 1) means the link applies to trains travelling towards the ribbon's finish (checked on the route: with
  that reading 526 of the 989 extra links lie ahead of their signal's link 0 along the set points and 2 only behind; the
  rest are down branches the points are not set for).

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

- `GetControlMode()` = the blueprint's mode. `GetCurrentControlMode()` = the component's present one (`+156`), which is
  **always 0 in play**: only loading data and loading a save write it, and both put it back to 0. Nothing in play changes it.
- On such a change `NotifyControlModeChange(mode)` resets the signal, sets the present mode to 0 and calls the script's
  `OnControlModeChange(mode)` once, if there is one.
- Saving a game stores the present mode of the signals whose blueprint mode is not 0. Loading it calls
  `SetInitialControlMode` for those, so their scripts see `OnControlModeChange(0)` ([save-load.md](save-load.md), rule 5).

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
   facing being looked for (and invert the facing flag). **The walk ends there, as at the end of the track, if the points do not join
   the two edges**: they are set for another branch (met from behind, trailing), or are still moving (transition not at 1.0).
   So the signal of a siding finds no connected link, and stays at danger, while the points ahead lie for the main line.
   * The walks to the next signal for `FindNextSignalLink` (a train's passing messages, asking to pass) and `FindNextSignalHead`
     end there too. The walk that tells signals of a junction change does not: it goes through.
   * Crossings and slips have a state as well (the pair of edges joined now), so a walk ends at one set for the other road.
     Not in the engine: its crossings have no state.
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
4. Returns `found` (1 when a signal was reached, even for `message < 0`, which delivers nothing, so negative messages
   are a pure probe) and the end-of-track flag, both as the integers 1 and 0, not booleans (`cScriptState::PushInt`;
   so `if found then` is always taken). The whole walk is behind a global flag (`0x18167CE78`, not identified);
   with it clear nothing is sent and `found` is false.
- Delivery is synchronous and re-entrant: the receiver's `OnSignalMessage` runs, and may itself send, before the sender's
  call returns.
- Nothing limits how many signals a message passes on through except the native stack. Lua's own limit on nested C calls
  is 200 (`luaD_call` 0x18104D1B0, the stock value: 199 can be open, the 200th fails), counted per Lua state, so per
  signal script: a signal reached again and again while still in earlier calls fails with "C stack overflow", but a long
  line of different signals does not. All calls from C into that script count (a message, `Update`, a function given to
  `pcall`, a metamethod), not those a script makes itself. A coroutine starts at 0 (resume, 0x18104DB40, adds nothing).
  't Groene Hart sends one message through 134 signals (seen in the engine).
- `"DoNotForward"` in `argument` is just a string. The game never reads it; the script decides about forwarding.

### `GetNextSignalState(argument, direction, link, index)` and `GetNextDistantState(...)`

1. Find the own link with that index and start the walk (mode flag 1, facing flag `link != 0`). Each further step starts
   again from the signal just found, so skip-own and facing are relative to the latest signal, not the first.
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

`Lua_GetLinkSpeedLimit` (0x180AE83B0), read in IDA: index 1..N-1 returns the record's `SpeedLimit` (0 -> -1); an index
outside that range other than 0 returns **-1**; **index 0** finds the link property with that index and asks the track
speed-limit service (`iface 0x18171D200`, virtual `+24`: position, out unit, out speed) for the limit at its position,
and returns the service's **raw integer speed, unconverted**, that is in the unit of the track rules (0 = mph,
1 = km/h; see [track.md](track.md)), not m/s. `GetTrackSpeedLimit(index)` (0x180AE7910) asks the same service at the
link's position and converts: mph x 0.44704 or km/h x 0.27778, giving m/s as a float. So the two differ by that
factor for link 0.

### Other getters (all read in IDA, trivial)

| Call | Result |
|---|---|
| `GetLinkCount` | blueprint link count `N`; no result when there is no blueprint data |
| `GetControlMode` | blueprint initial control mode |
| `GetCurrentControlMode` | 0 (see "Control mode") |
| `GetJunctionType` | blueprint junction type |
| `GetAspectLimitingSpeed` | component `+152` (unit presumably m/s; who writes it and its initial value are not read) |
| `GetClientData` | component string at `+128` (also saved) |
| `GetConsistSpeed` | speed of the consist the signal is currently handling, from the consist manager's current consist |
| `GetConsistType` | the `ServiceClass` of that train's driver, 0 to 10 as the SDK lists them; 0 without a driver or when no train is being handled ([GetConsistType](lua-api/GetConsistType.md)). Not the `ConsistType` of a consist blueprint |
| `GetId` | `Area` (`+136`) followed by `Number` (`+144`) with nothing between (`Lua_GetId` 0x180AE8A00); not the GUID. Empty when both are empty, as on every signal of the Great Western route |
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
| 2 | JN_STATE_CHANGE | `Network::cTrackNode::vf7_o56`, per signal link next to the node | `"1"` when the points start to move, `"0"` when they have arrived and at load (**seen**) | 1 | the signal link's index |
| 3 | INITIALISE_TO_PREPARED | consist walk `cConsist::vf111` (second half) | "" | -1 | link index |
| 4 | REQUEST_TO_PASS | `cConsist::vf130`, when the player approves passing a signal at danger | "" | 1 | the link index |
| 10 | OCCUPATION_INCREMENT | `cConsist::vf89`, consist placed or coupling changed | "" or `"DoNotForward"` | 1 | link index |
| 11 | OCCUPATION_DECREMENT | `cConsist::vf90`, consist removed or coupling changed (not seen) | "" or `"DoNotForward"` | 1 | link index |
| other | script-defined | `SendSignalMessage` from any signal script | script's own | see above | see above |

The numbers and the senders are IDA facts. The mapping of 0, 1 and 3 to the SDK names is by the documented SDK list and is
not confirmed. The names come from memory of the SDK, not from a document checked in this pass.

**10 and 11 are about trains appearing and disappearing, not moving.** `vf89` (10) is called when a consist is created,
spawned (`cScenarioManager::placeConsistAtSpawn`) or coupled/uncoupled (`cConsistManager`; consist.md, rules 17 and 18), `vf90` (11) before
coupling/uncoupling or removal. `vf111` (1 and 3) is called by the consist manager (`vf62`).

**Which links (`vf89`, `vf90`, `vf111`, same shape).** Two walks, one from each end of the consist, going through it and on.
Each visits signal links of one facing in turn: a link no farther from its start than the consist's length (under the train)
gets `"DoNotForward"` and the walk goes on; the first link farther than that gets `""` and the walk ends (also ends at
distance 0 or when no link is left). Messages 10, 11 and 1 go to links facing **against** the walk, with direction 1;
message 3 to links facing **with** it, direction -1. Nothing is sent for a consist of length 0. This gives two each of 10,
1 and 3 for a train with no signal under it, as **seen**.

**Seen:** besides 0 and 2, the game itself sent only six messages, all at load for the player's train: 10 (links 0 and 1),
1 (links 0 and 1) and 3 (two, link 0). **No 10 or 11 came from the game while the train moved**: moving-train occupancy is
the scripts' own work from `OnConsistPass`.

## Load order

**Seen**, and the order matters: the scripts' `Initialise`; junction message `"0"` to the signals beside each junction
(from the initialiser pass, while scripts are still loading); message 10 for the player's train; message 0 to every signal
(`SendResetToAllSignals`, link index 0, from `Network::cManager::vf18`); messages 1 and 3; then the first `Update`.

Stock scripts answer message 0 by running `Initialise` again, which clears their occupancy counts. Both 10 and 1 add one to
those counts, so the reset has to come between them: with it after neither, or before both, a signal behind the train stays
at danger for good.

## Junction message

For each connection of a junction's node, the walk goes away from the node, following junction settings, to the first
signal link that faces the node (against the walk), of any link index, and sends it `(2, "1" or "0", 1, linkIndex)`.
`cTurnoutPattern::setState` sends `"1"` as the points start to move and the node's update sends `"0"` when the transition
time has passed. Stock scripts act only on `"0"`.

## `SendConsistMessage` from a signal

`Network::cSignalComponent::Lua_SendConsistMessage` hands the pair to the consist being handled
(`cConsist::vf78`, 0x180C1F720), which reads the number. Player's train:

| Message | What happens |
|---|---|
| 11 | built-in AWS: `cEngine::vf10` (0x180BC9590) with whether the argument is `"clear"`; in cabs with no AWS of their own it sets the controls `AWS` and `AWSReset` to 0, then for "clear" adds 1 to `AWSClearCount`; otherwise sets `AWSWarnCount` to 1 and starts a **3.7 s** timer (the float argument if positive; the caller passes none) and clears the "brake applied" flag. Nothing happens without an `AWSReset` control or when the global mode (`*(0x1823C2710 + 24)`, read by `cEngineSimCabControls::GetControlType` 0x180C41C00) is not 2. That global is the control type set by `cEngineSimCabControls::selectController` (0x180C42810): 0 StopGo, 1 Intermediate, 2 Expert. So AWS acts only at Expert. **The timer is real**: the per-frame engine update (`sub_180BC9130` calls 0x180BCAC20, run while the timer is above 0 or the flag is set) takes the driver's `AWSReset` control: if above 0 it sets `AWS`, `AWSReset` and `AWSWarnCount` to 0 and clears the timer and flag; otherwise it subtracts the frame time and at 0 sets `EmergencyBrake` to 1 every frame (and a status value 2 on a singleton the first time) until the driver presses reset. A consist that is not the player's gets `AWSReset` set to 1 at expiry instead, i.e. it acknowledges itself. |
| 12 | TPWS: `cEngine::vf11` (0x180BC9800): the argument `"blocked"` or `"overspeed2"` sets `EmergencyBrake` to 1, counted against the safety systems. The grid's own script checks the speed. Stock Kuju grids send `"overspeed"`, which does nothing; the "UK TPWS OSS" grids send `"overspeed2"`. Not at the simplest driving level (option 0, `GameplayControlMethod`, has to be above 0), and not if the driver has permission to pass the next signal after the grid (below) |
| 14 | signal passed at danger (`cEngine::vf14` 0x180BC9D60), unless the driver has permission to pass this signal (below); passing any signal at danger uses the permission up. When the player option `GameplayExitOnSPAD` is on (option 15 of `iOptions`), or a career scenario (kind 3, `eCareerScenarioClass`) is loaded (`cScenarioManager::vf12`), the scenario ends as failed with reason 10 `GameOverSPAD` (`cErrorMonitor::GameOver` 0x180C853E0); otherwise `cErrorMonitor::RecordOperationalError` (0x180C856F0) adds an operational error of type 2 to the score. The option is a boolean of the player profile (`cPlayerProfile` +312, `vf68`; its default is off: the reset `cPlayerProfile::vf50` sets it to 0). The engine fails the drive for either reason (setting `exit_on_spad`, off by default, in Settings) and keeps the score as a per-type sum of operational errors (`RecordOperationalError(2, 1.0)`; [scenarios.md](scenarios.md), "Operational errors"). |
| 15 | `cEngine::vf15`: the engine script's `OnCustomSignalMessage(argument)` |
| others | nothing |

Trains other than the player's only log it.

## Request to pass at danger (`cConsist::vf130`)

Inputs `PassAtDangerAhead` (Tab) and `PassAtDangerBehind` (Ctrl+Tab), from the drive mode's input map.

1. A new request ends any earlier permission. The signal asked about is the first one on from the end of the train
   (ahead or behind, as asked) that faces it and whose script has a state (link 0). Nothing happens unless that state is 2.
2. The driver object decides, going from that signal along the track as the points lead, stretch by stretch, to the next
   `Stopping` signal's link 0 that faces the same way, or to the end of the track:
   - a train other than the player's stands on the stretch, and the current instruction is a coupling job about one of
     its vehicles: **approved** at once;
   - any other train stands there: **denied**, except in free roam;
   - points ahead are set against the way: **denied**;
   - nothing of that: **approved**.
3. Approved: the signal gets `OnSignalMessage(4, "", 1, linkIndex)`, and the permission holds for 120 s of driving. The player is
   told either way. If it runs out while that signal is still the next one and at 2, the player is told that too.
4. While it holds, passing that signal at danger counts for nothing (message 14), and TPWS grids whose next signal is that one
   do not brake (message 12). Passing any signal at danger ends it.

## Next restrictive signal (`cConsist::FindNextRestrictiveSignal`)

A walk ahead of the train, up to the given distance. The first signal link counts when all of: its distance is more than
0.01 m ahead; link index 0; the signal is `Stopping`; its script's `GetSignalState()` is 1 or 2; and it faces the
required way. Running past the distance limit ends the search, reporting the limit. So the state values are 0 = clear,
1 = warning, 2 = stop (`cSignalProperty::vf10` is `Stopping and state in {1, 2}`).

## Which signals the player is shown

The HUD's track profile and the route map show a signal only at its link 0 and only if it is `Stopping`
(`IsStoppingSignal`; one with no blueprint data counts as stopping). In a career scenario the map shows none. The profile also wants the link to face the way of
the train. Nothing else about the object counts: not its script, its name or its state. So what a route builder
made as a signal to give it a script or a plate (kilometre posts, switch numbers, speed figures, station name boards) is
not shown, and neither are repeaters, departure lights and crossing lights with `Stopping` false. Buffer stops with it true are.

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

**Who triggers 8.** The consist update (`cConsist::vf74`, every frame) calls `cConsist::SlingshotConsistFollower`
(0x180C326A0): a temporary follower cloned from the rear one is moved back R and then forward 2R plus the train's length,
triggering each property it passes (`cNetworkFollower::CheckForTriggers` 0x180B29920, follower kind 3 gives code 8). R is
**1250 m**, set in the `cConsist` constructor (0x180C174D0). Codes 1 to 7 are never triggered. Level crossing
properties are swept the same way ([level-crossings.md](level-crossings.md)).

The previous distances are cached per link in the consist (`cConsist::vf25`/`vf26`, 0x180C18420/0x180C184E0). The script
is **not called the first time** a link comes into range, and a link that leaves range is forgotten. Links of either facing
are called. A negative link index is passed as 0.

**Facing.** The distances are measured in the consist's direction. When the follower's facing (follower `+128`) differs
from the link's facing (`cSignalProperty::vf3`, `+104`), the dispatcher negates both current distances before caching
them and calling the script, so a link facing against the train sees it from its far side: positive means the train has
not reached it yet *as that link sees it*. Without this, signals for the other line take our train for theirs (they send
occupation messages the wrong way, and opposite AWS/TPWS and SPAD checks fire). Level crossings get the distances
unflipped (`cLevelCrossingComponent::vf12` 0x180B055F0).

**`OnConsistPass` (seen, 424086 calls, 34 scripts).**

- The four numbers are signed distances in metres along the track from the link to the consist's two ends; positive =
  the link is still ahead. `front - back` is minus the consist length (-70.07 for the 3-car 166).
- `prevFrontDist, prevBackDist` are exactly the current values of the previous call for that link.
- Called every frame (median 12.4 ms, like `Update`), also when the train is standing, while the link is within about
  1320 m of the consist, both ahead and behind.
- A pass is detected by the script from the change of sign. `linkIndex` 0..3 seen.

Skipped with `-DisableSignals`.

## Timing

- Load order: above.
- Junction messages come when points are thrown and when they arrive; 4 from the player's request.
- Message delivery is immediate; `SendSignalMessage` returns after the receiver has run.
- `Update` runs every frame for scripts that called `BeginUpdate`.

## Edge cases

- A script without `GetSignalState` reads as -1; the walk treats the signal as transparent. A walk with no signal ahead
  answers 0.
- `SendSignalMessage` with `message < 0` is a probe.
- The loop guard in the walk is a set of visited properties; revisiting ends the walk with the default answer.
- Link indices outside `1..N-1` for the record getters fall back to defaults (above).
- `-DisableSignals` (a command line option) turns off the consist walk `cConsist::vf111` and the property event
  dispatcher.

## Theatre indicators (seen headless, installed scripts)

The stock Pro scripts read `GetLinkFeatherChar` (the character code), turn it into the character themselves and call
`SetText` on the head's `Theatre Indicator` child (set 0), whose model has a `primarydigits_1` text. So they need
nothing of the game beyond `SetText`. Their debug line naming `theatre_character_<code>` is only text.

## IDA references

IDB names are used where they exist; the `sub_` ones listed here were renamed in this pass.

| Rule | Function | Address | What is there |
|---|---|---|---|
| Walk | `Network::cSignalProperty::vf20` (FindSignal) | 0x180AEB4A0 | the track walk; local `cSignalProperty::FindSignal` enumerator |
| Walk ends at points | `cTrackNetwork::vf8` (walk of `FindNextSignalLink`), `cConsist::FindNextSignalHead`; junction change walk `cTrackNode::vf7_o56`; blades home before "0" `cTurnoutPattern::update`; state of a crossing `cCrossingPattern::getState` | 0x180AB8C60, 0x180C2A950; 0x180B31E10; 0x180AF6E40; 0x180AD5B60 | |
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
| Permission to pass | `cDriver::RequestPassSignalAtDanger`, `cConsist::FindNextSignalHead`; frame update `cConsist::vf72` | 0x1808B25F0, 0x180C2A950; 0x180C1DE30 | rules 1-4 of "Request to pass at danger" |
| Consist script message | `cConsist::vf78`, `cEngine::vf10`, `vf11`, `vf14`, `vf15` | 0x180C1F720, 0x180BC9590, 0x180BC9800, -, 0x180BC9DF0 | routing by message number, above |
| Pass triggers | `cConsist::vf74`, `cConsist::SlingshotConsistFollower`, `cNetworkFollower::CheckForTriggers`, `cSignalProperty::vf15_o8`, `Network::DispatchPropertyTrigger` | -, 0x180C326A0, 0x180B29920, 0x180AEC330, 0x180B47820 | `OnConsistPass` chain; R set in `cConsist::cConsist` 0x180C174D0 |
| Reset caller | `Network::cManager::vf18` | 0x180AFECB0 | calls `SendResetToAllSignals` |
| Link finder | `Network::cSignalLinkFinder::vf1` | 0x180B4DE10 | match signal component + link index |
| Initialiser | `Network::cNetwork::cSignalInitialiser::vf1` | 0x180AC36D0 | junction nodes -> `cTrackNode::vf7_o56(0)` |
| Walk filter | FindSignal visitor | 0x180AEC620 | start-seen, facing and skip-own tests |
| Restrictive signal | `cConsist::FindNextRestrictiveSignal` (IDB `cConsist::vf144`), `cConsist::RestrictiveSignalPredicate` | 0x180C2B270, 0x180C3E070 | rules above |
| Stopping flag | `Network::cSignalComponent::IsStoppingSignal` | 0x180AE3860 | blueprint `+12` |
| Shown on the HUD | `kWin::cTLOPropertyEnumerator` (visitor) | 0x180F11FC0; signals (kind 5) at 0x180F122D7 | link index, `Stopping` (`cSignalProperty::vf7` 0x180AEB200), facing |
| Shown on the map | `c2DMap` `cUberEnumerator::EnumerateProperty` | 0x1809A46A0; signals from 0x1809A4CFF | link index, `Stopping` |
| Consist walk step | `cConsist::FindNextSignalLink` | 0x180C37170 | next link of a facing |
| Enum tables | JunctionType, ControlMode | 0x181620568 | 24-byte rows: name pointer, value |
| Plate text | `Network::cSignalComponent::WriteSignalText`, `WriteSignalTextTask` | 0x180AE4FC0, 0x180AE98F0 | ClientData, else Area / Number, to the own render's Primary/SecondaryText |
| Plate text | `cEntity::QueryInterface`, `cSceneryRender::SetText` | 0x1806F9B00, 0x1808E6910 | own entity and components only; text is not passed on |
| Speed sign text | `Network::cSignalComponent::WriteSpeedSignText`, `Network::cSpeedLimitHolder::GetSpeedLimit` | 0x180AE5FD0, 0x180B4A8C0 | primary/secondary limits written as `%d` |
| `GetId` | `Network::cSignalComponent::Lua_GetId` | 0x180AE8A00 | Area `+136` then Number `+144` |
| Limited to yellow | `Network::cSignalComponent::Lua_GetLinkLimitedToYellow` | 0x180AE8030 | record `+16`, pushed as an integer |
| OnConsistPass facing | `cConsist::vf25`, `vf26` | 0x180C18420, 0x180C184E0 | cached distances, negated when follower `+128` and property `+104` facings differ |
| Script results | `cScriptState::PushString`, `PushFloat`, `PushInt`, `PushNil` | 0x180D0CD70, 0x180D0CD40, 0x180D0CD10, 0x180D0CDC0 | no boolean push |

## Open questions

- A capture with coupling or AI trains, to see 10 and 11 at run time.
- Some signals got message 0 more than once at load in the capture, a few with link indices above 0; not explained.
- Dispatcher copies of the walkers (`cSignalFinder`) belong to G08.

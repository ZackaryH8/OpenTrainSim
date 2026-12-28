# ShowAlertMessageExt

Status: draft
Script types: scenario (traced); other scripts can reach it through `SysCall` too
Direction: called by script
Subsystem: (tbd)

## Registered by
- ScenarioManager (`cScenarioManager`; access: `SysCall("ScenarioManager:ShowAlertMessageExt")`; IDB `cScenarioManager::Lua_ShowAlertMessageExt`)

## Signature
`ShowAlertMessageExt(title, message, time, event) -> none documented`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| title | string | title |
| message | string | text |
| time | number | s the box is held, 0 or less = indefinite; 5 if not given |
| event | string | event fired when the message is clicked |

| Return | Type | Units | Meaning |
|---|---|---|---|

## Behaviour
If title or message is a UUID it is used as a key into the language table.

## Timing
The box (`cMessage`) goes through three spells: 0.75 s coming, then `time`, then 0.75 s going. It is on screen for
`time + 1.5` s, checked once a frame. So the Class 317 and 365 scripts' 0.5 s warning, sent again about every 2 s,
looks steady. It does not count while the game is paused; moving the mouse over the box starts its time again.

Alerts stack in their own column, oldest on top and 5 pixels apart, while other message boxes replace one
another. The same alert sent again does not add a box (seen in the game; `cMessageManager::vf9` itself has no check,
so where this is done is not known).

## Edge cases
(tbd)

## IDA references
| Function | Address | What is there |
|---|---|---|
| `cScenarioManager::Lua_ShowAlertMessageExt` | 0x180ca2880 | default time 5 s; calls slot 9 of the message manager |
| `cMessageManager::vf9` | 0x180f27d10 | makes the box; alerts use `dialogs/MessageBoxTrain.dlg` |
| `sub_180DAFDE0` | 0x180dafde0 | sets the box's time (+0x178), 0 or less = never |
| `cMessage::update` | 0x180daffe0 | the spells (state +0x16C) |

## Evidence
Confidence: static
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/scenario-function-reference

Name: registered in GameManagerVC64.dll. Trace: offered by ScenarioManager (S02 captures); no call traced.

## Open questions
- Arguments and returns are not traced, only that the name is offered.

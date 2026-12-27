# UnhideDriverInstruction

Status: draft
Script types: scenario (traced); other scripts can reach it through `SysCall` too
Direction: called by script
Subsystem: (tbd)

## Registered by
- ScenarioManager (`cScenarioManager`; access: `SysCall("ScenarioManager:UnhideDriverInstruction")`; IDB `cScenarioManager::Lua_UnhideDriverInstruction`)

## Signature
`UnhideDriverInstruction(index) -> none documented`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| index | number | instruction index |

| Return | Type | Units | Meaning |
|---|---|---|---|

## Behaviour
Shows a target of the player's instructions that was `Hidden`. `index` counts all targets of all instructions, in their order,
from 0.

## Timing
Immediate.

## Edge cases
An index past the end does nothing.

## Evidence
Confidence: doc
- http://ts1sdk.dovetailgames.com/reference-manual/ts-new-features/train-simulator-2015

Name: registered in GameManagerVC64.dll. Trace: offered by ScenarioManager (S02 captures); no call traced.

## Open questions
- None.

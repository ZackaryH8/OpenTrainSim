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
(tbd)

## Timing
(tbd)

## Edge cases
(tbd)

## Evidence
Confidence: doc
- http://ts1sdk.dovetailgames.com/reference-manual/ts-new-features/train-simulator-2015

Name: registered in GameManagerVC64.dll. Trace: offered by ScenarioManager (S02 captures); no call traced.

## Open questions
- Index base.

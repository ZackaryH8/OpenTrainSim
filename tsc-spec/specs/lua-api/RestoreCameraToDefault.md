# RestoreCameraToDefault

Status: draft
Script types: scenario (traced); other scripts can reach it through `SysCall` too
Direction: called by script
Subsystem: (tbd)

## Registered by
- ScenarioManager (`cScenarioManager`; access: `SysCall("ScenarioManager:RestoreCameraToDefault")`; IDB `cScenarioManager::Lua_RestoreCameraToDefault`)

## Signature
`RestoreCameraToDefault(lerpTime) -> none documented`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| lerpTime | number | s it takes |

| Return | Type | Units | Meaning |
|---|---|---|---|

## Behaviour
Turns the cab camera evenly back to the seat's own direction, with zoom 0.

## Timing
Takes `lerpTime`.

## Edge cases
None found.

## Evidence
Confidence: doc
- http://ts1sdk.dovetailgames.com/reference-manual/ts-new-features/train-simulator-2014

Name: registered in GameManagerVC64.dll. Trace: offered by ScenarioManager (S02 captures); no call traced.

## Open questions
- None.

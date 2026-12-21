# GetConditionStatus

Status: draft
Script types: scenario (traced); other scripts can reach it through `SysCall` too
Direction: called by script
Subsystem: (tbd)

## Registered by
- ScenarioManager (`cScenarioManager`; access: `SysCall("ScenarioManager:GetConditionStatus")`; IDB `cScenarioManager::Lua_GetConditionStatus`)

## Signature
`GetConditionStatus(condition) -> number`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| condition | string | condition name |

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | number | - | 0 = not yet met, 1 = succeeded, 2 = failed |

## Behaviour
Reads the saved status only; does not run a test.

## Timing
(tbd)

## Edge cases
(tbd)

## Evidence
Confidence: doc
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/scenario-function-reference

Name: registered in GameManagerVC64.dll. Trace: offered by ScenarioManager (S02 captures); no call traced.

## Open questions
- Arguments and returns are not traced, only that the name is offered.

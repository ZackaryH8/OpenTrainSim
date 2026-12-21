# BeginConditionCheck

Status: draft
Script types: scenario (traced); other scripts can reach it through `SysCall` too
Direction: called by script
Subsystem: (tbd)

## Registered by
- ScenarioManager (`cScenarioManager`; access: `SysCall("ScenarioManager:BeginConditionCheck")`; IDB `cScenarioManager::Lua_BeginConditionCheck`)

## Signature
`BeginConditionCheck(condition) -> boolean`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| condition | string | condition name |

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | number | - | 1 if accepted (traced); 0 if already scheduled (docs, not traced) |

## Behaviour
The condition is tested until it succeeds or fails; the result is then saved.

## Timing
(tbd)

## Edge cases
(tbd)

## Evidence
Confidence: doc
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/scenario-function-reference

Name: registered in GameManagerVC64.dll. Trace: offered by ScenarioManager (S02 captures).

## Open questions
- Only a few calls traced.

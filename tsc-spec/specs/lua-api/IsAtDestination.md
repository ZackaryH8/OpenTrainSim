# IsAtDestination

Status: stub
Script types: scenario (traced); other scripts can reach it through `SysCall` too
Direction: called by script
Subsystem: (tbd)

## Registered by
- ScenarioManager (`cScenarioManager`; access: `SysCall("ScenarioManager:IsAtDestination")`; IDB `cScenarioManager::Lua_IsAtDestination`)

## Signature
`IsAtDestination(service, dest) -> ?`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| service | ? | ? |
| dest | ? | ? |

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | ? | - | ? |

## Behaviour
Only the argument names are usable.

## Timing
(tbd)

## Edge cases
(tbd)

## Evidence
Confidence: usage
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/scenario-function-reference

Name: registered in GameManagerVC64.dll. Trace: offered by ScenarioManager (S02 captures); no call traced.

## Open questions
- The docs' description is a copy of TriggerDeferredEvent, so argument and return meanings are unknown.

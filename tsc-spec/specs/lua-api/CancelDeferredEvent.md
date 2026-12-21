# CancelDeferredEvent

Status: draft
Script types: scenario (traced); other scripts can reach it through `SysCall` too
Direction: called by script
Subsystem: (tbd)

## Registered by
- ScenarioManager (`cScenarioManager`; access: `SysCall("ScenarioManager:CancelDeferredEvent")`; IDB `cScenarioManager::Lua_CancelDeferredEvent`)

## Signature
`CancelDeferredEvent(event) -> boolean`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| event | string | event name |

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | boolean | - | false if no longer scheduled |

## Behaviour
(tbd)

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

# TriggerDeferredEvent

Status: draft
Script types: scenario (traced); other scripts can reach it through `SysCall` too
Direction: called by script
Subsystem: (tbd)

## Registered by
- ScenarioManager (`cScenarioManager`; access: `SysCall("ScenarioManager:TriggerDeferredEvent")`; IDB `cScenarioManager::Lua_TriggerDeferredEvent`)

## Signature
`TriggerDeferredEvent(event, time) -> boolean`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| event | string | event name |
| time | number | s until it fires |

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | number | - | 1 if accepted (traced); 0 if already scheduled (docs, not traced) |

## Behaviour
Survives a game save.

## Timing
One event fires per update; equal expiry times fire on successive frames.

## Edge cases
(tbd)

## Evidence
Confidence: doc
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/scenario-function-reference

Name: registered in GameManagerVC64.dll. Trace: offered by ScenarioManager (S02 captures).

## Open questions
- Only a few calls traced.

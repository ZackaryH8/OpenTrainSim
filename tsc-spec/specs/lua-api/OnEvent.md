# OnEvent

Status: draft
Script types: scenario (traced)
Direction: called by game (callback)
Subsystem: (tbd)

## Called by
- scenario manager

## Signature
`OnEvent(event) -> number`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| event | string | event name |

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | number | - | 1 = handled, 0 = unknown event |

## Behaviour
(tbd)

## Timing
`TriggerDeferredEvent` with 0.1 s led to `OnEvent` about 0.1 s later. Nine events, all returning 1.

## Edge cases
(tbd)

## Evidence
Confidence: doc
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/scenario-function-reference

Name: string looked up by GameManagerVC64.dll. Trace: `luaapi-scenario-20261219`.

## Open questions
- Return values other than those in the trace.

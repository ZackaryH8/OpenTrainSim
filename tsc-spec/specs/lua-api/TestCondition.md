# TestCondition

Status: draft
Script types: scenario (traced)
Direction: called by game (callback)
Subsystem: (tbd)

## Called by
- scenario manager

## Signature
`TestCondition(condition) -> number`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| condition | string | condition name |

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | number | - | 0 = not yet met, 1 = succeeded, 2 = failed |

## Behaviour
The scenario script's answer to `BeginConditionCheck(condition)`. Any answer other than 0 ends the check and is kept:
`GetConditionStatus` gives it, targets with that `Condition` go by it, and a saved game has it.

## Timing
Called on every tick, starting in the tick of `BeginConditionCheck`. It returned 0 66 times, then 1, and was not called again.

## Edge cases
None found.

## Evidence
Confidence: doc
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/scenario-function-reference

Name: string looked up by GameManagerVC64.dll. Trace: `luaapi-scenario-20261219`.

## Open questions
- None.

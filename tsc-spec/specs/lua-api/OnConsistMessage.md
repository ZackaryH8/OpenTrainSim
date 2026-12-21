# OnConsistMessage

Status: draft
Script types: engine/wagon (inferred, unconfirmed)
Direction: called by game (callback)
Subsystem: (tbd)

## Called by
- rail vehicle

## Signature
`OnConsistMessage(message, argument, direction) -> none documented`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| message | number | message ID |
| argument | string | payload |
| direction | number | as passed to SendConsistMessage |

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
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/engine-function-reference

Name: string looked up by GameManagerVC64.dll. No trace yet.

## Open questions
- Return value.

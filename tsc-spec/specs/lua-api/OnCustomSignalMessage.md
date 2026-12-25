# OnCustomSignalMessage

Status: draft
Script types: engine (inferred, unconfirmed)
Direction: called by game (callback)
Subsystem: (tbd)

## Called by
- engine

## Signature
`OnCustomSignalMessage(argument) -> none documented`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| argument | string | payload from the signal |

| Return | Type | Units | Meaning |
|---|---|---|---|

## Behaviour
Called for a signal's `SendConsistMessage` with message number 15 only (IDA `cEngine::vf15`, 0x180BC9DF0). The argument is
the signal's. See [signalling.md](../signalling.md).

## Timing
(tbd)

## Edge cases
(tbd)

## Evidence
Confidence: doc
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/signalling-function-reference

Name: string looked up by GameManagerVC64.dll. No trace yet.

## Open questions
- Confirm against a trace (S02).

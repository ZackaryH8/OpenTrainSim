# OnSignalMessage

Status: draft
Script types: signal (+ engine?) (inferred, unconfirmed)
Direction: called by game (callback)
Subsystem: (tbd)

## Called by
- signal; network manager; track node; consist

## Signature
`OnSignalMessage(message, parameter, direction, linkIndex) -> none documented`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| message | number | message type |
| parameter | string | payload |
| direction | number | 1 = came from in front, -1 = from behind |
| linkIndex | number | link that received it |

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
- Dovetail SDK docs, "Basic Signal Scripting"

Name: string looked up by GameManagerVC64.dll. No trace yet.

## Open questions
- Confirm against a trace (S02).

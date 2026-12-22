# OnConsistApproach

Status: draft
Script types: level crossing (inferred, unconfirmed)
Direction: called by game (callback)
Subsystem: (tbd)

## Called by
- level crossing

## Signature
`OnConsistApproach(front, back, speed)`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| front | number | first value of the track event, as OnConsistPass gets; taken to be the front distance |
| back | number | second value; taken to be the back distance |
| speed | number | m/s, absolute speed of the consist the consist manager reports as current (taken to be the player's) |

| Return | Type | Units | Meaning |
|---|---|---|---|

## Behaviour
Sent to a level crossing by the same track events that drive `OnConsistPass`, with these three numbers. Event code 8 (the pass) does not call it.

## Timing
When the track network reports an event for the crossing.

## Edge cases
None found.

## Evidence
Confidence: static analysis (2026-12-21)

Name: string looked up by GameManagerVC64.dll. No trace yet.

## IDA references
- `Network::cLevelCrossingComponent::vf12` 0x180b055f0

## Open questions
- Signs and units of the two distances, and whether `speed` is the approaching train's; needs a capture.

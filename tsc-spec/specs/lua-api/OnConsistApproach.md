# OnConsistApproach

Status: draft
Script types: level crossing
Direction: called by game (callback)
Subsystem: (tbd)

## Called by
- level crossing

## Signature
`OnConsistApproach(front, back, speed)`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| front | number | signed distance to the front of the train, m, as OnConsistPass's `frontDist` |
| back | number | the same for the back of the train |
| speed | number | m/s, absolute speed of the consist the consist manager reports as current (taken to be the player's) |

| Return | Type | Units | Meaning |
|---|---|---|---|

## Behaviour
Sent to a level crossing by the same track events that drive `OnConsistPass`: event code 8, and only that code, calls it. See [../level-crossings.md](../level-crossings.md).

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
- Whether `speed` is that of the train the distances are to, or of the player's; needs a capture with two trains.

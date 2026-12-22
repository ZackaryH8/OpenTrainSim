# OnConsistPass

Status: draft
Script types: signal / track object (inferred, unconfirmed)
Direction: called by game (callback)
Subsystem: (tbd)

## Called by
- fixed network objects (signals, mileposts, hazards, platform gates...)

## Signature
`OnConsistPass(prevFrontDist, prevBackDist, frontDist, backDist, linkIndex) -> none documented`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| prevFrontDist | number | front of train at the last check |
| prevBackDist | number | back of train at the last check |
| frontDist | number | front now |
| backDist | number | back now |
| linkIndex | number | link being crossed |

| Return | Type | Units | Meaning |
|---|---|---|---|

## Behaviour
Positive distance = behind the link, negative = beyond it. Seen in capture (2026-12-22): called every frame while within about 1320 m, also when standing; `prev*` equal the last call's current values. See [signalling.md](../signalling.md).

## Timing
(tbd)

## Edge cases
(tbd)

## Evidence
Confidence: doc
- Dovetail SDK docs, "Basic Signal Scripting"
- Dovetail SDK docs, "Signal Scripting Essentials"

Name: string looked up by GameManagerVC64.dll. No trace yet.

## Open questions
- The function reference calls this OnConsistPassed; the binary and the guides use OnConsistPass.

# OnResume

Status: draft
Script types: engine/wagon?, scenario (inferred, unconfirmed)
Direction: called by game (callback)
Subsystem: (tbd)

## Called by
- consist; scenario manager

## Signature
`OnResume()`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|

| Return | Type | Units | Meaning |
|---|---|---|---|

## Behaviour
Called with no arguments where defined.

- **Vehicle scripts**: once their train has been read, with its controls, simulation, cargo and driver back in place.
  Also at a rolling start, which reads the player's train from a file of the same kind.
- **The scenario's script**: when the drive begins from a saved game, after all vehicles'. Not at a rolling start.

## Timing
After `Initialise`, and after the saved values of the controls were reported with `OnControlValueChange`; before the first `Update`.

## Edge cases
The scenario's `OnResume` should return a value: false or nothing is logged as an error and changes nothing.

## Evidence
Confidence: static analysis (2026-12-21)

Name: string looked up by GameManagerVC64.dll. No trace yet.

## IDA references
- `cConsist::SerializeIO` (reading) 0x180c18800
- `cScenarioManager::vf86` 0x180c9d1d0

## Open questions
- None. The whole order: [saved games](../save-load.md).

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
Called with no arguments where defined: in each vehicle's script after its consist has been read from a save, and in the scenario script.

## Timing
After loading a save.

## Edge cases
None found.

## Evidence
Confidence: static analysis (2026-12-21)

Name: string looked up by GameManagerVC64.dll. No trace yet.

## IDA references
- `cConsist::vf6 (serialise, pass 0 while loading)` 0x180c18800
- `cScenarioManager::vf86` 0x180c9d1d0

## Open questions
- Order relative to `Initialise` (see [script lifecycle](../script-lifecycle.md), rule 15), and what triggers the scenario call.

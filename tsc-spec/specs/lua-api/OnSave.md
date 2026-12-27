# OnSave

Status: draft
Script types: engine/wagon? (inferred, unconfirmed)
Direction: called by game (callback)
Subsystem: (tbd)

## Called by
- consist

## Signature
`OnSave()`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|

| Return | Type | Units | Meaning |
|---|---|---|---|

## Behaviour
Called with no arguments in each vehicle's script that defines it, before the consist is written to a save.

## Timing
Before anything of its train is written: every vehicle of a train hears it, then that train is saved, then the next one.

## Edge cases
None found.

## Evidence
Confidence: static analysis (2026-12-21)

Name: string looked up by GameManagerVC64.dll. No trace yet.

## IDA references
- `cConsist::SerializeIO` (writing) 0x180c18800

## Open questions
- None. The scenario's script and the signals' are not told of a save. The whole order: [saved games](../save-load.md).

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
During saving.

## Edge cases
None found.

## Evidence
Confidence: static analysis (2026-12-21)

Name: string looked up by GameManagerVC64.dll. No trace yet.

## IDA references
- `cConsist::vf6 (serialise, pass 1)` 0x180c18800

## Open questions
- Order relative to the scenario script's save.

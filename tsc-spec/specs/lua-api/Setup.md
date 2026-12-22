# Setup

Status: draft
Script types: engine sim (inferred, unconfirmed)
Direction: called by game (callback)
Subsystem: (tbd)

## Called by
- engine simulation + sub-component

## Signature
`Setup()`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|

| Return | Type | Units | Meaning |
|---|---|---|---|

## Behaviour
Called with no arguments, once, on the engine simulation script and on each sub-component script.

## Timing
While the engine simulation is being built.

## Edge cases
None found.

## Evidence
Confidence: static analysis (2026-12-21)

Name: string looked up by GameManagerVC64.dll. No trace yet.

## IDA references
- `cEngineSimComponent::setup` 0x180bcd7e0
- `cEngineSimSubComponent::vf8` 0x180bd2fd0

## Open questions
- None.

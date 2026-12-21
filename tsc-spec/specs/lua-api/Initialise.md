# Initialise

Status: draft
Script types: all (inferred, unconfirmed)
Direction: called by game (callback)
Subsystem: (tbd)

## Called by
- script state (all scripts)

## Signature
`Initialise() -> none documented`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|

| Return | Type | Units | Meaning |
|---|---|---|---|

## Behaviour
Set up script state.

## Timing
Signals: called when the signal is first activated as the route loads.

## Edge cases
(tbd)

## Evidence
Confidence: doc
- Dovetail SDK docs, "Basic Signal Scripting"

Name: string looked up by GameManagerVC64.dll. No trace yet.

## Open questions
- Timing for other script types (T02).

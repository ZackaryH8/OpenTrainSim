# OnApproachControl

Status: draft
Script types: signal / track object (inferred, unconfirmed)
Direction: called by game (callback)
Subsystem: (tbd)

## Called by
- fixed network objects

## Signature
`OnApproachControl (never called)`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|

| Return | Type | Units | Meaning |
|---|---|---|---|

## Behaviour
Not called by this build. The track event handler (event code 7) selects the function by name and returns without running it, so a script that defines it sees nothing. `OnConsistPass` (code 8) is the one that runs.

## Timing
Not called.

## Edge cases
None found.

## Evidence
Confidence: static analysis (2026-12-21)

Name: string looked up by GameManagerVC64.dll. No trace yet.

## IDA references
- `Network::cPropertyContainerComponent::vf12 (handler)` 0x180ad1400
- `Network::DispatchPropertyTrigger` 0x180b47820

## Open questions
- None of the components that share the handler overrides it; a second, separate caller was not found.

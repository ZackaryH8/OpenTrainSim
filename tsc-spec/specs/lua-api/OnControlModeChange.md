# OnControlModeChange

Status: draft
Script types: signal (inferred, unconfirmed)
Direction: called by game (callback)
Subsystem: (tbd)

## Called by
- signal

## Signature
`OnControlModeChange(mode)`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| mode | number | new control mode |

| Return | Type | Units | Meaning |
|---|---|---|---|

## Behaviour
Before the call the signal is reset and its current control mode is set to 0.

## Timing
When the game changes the mode; also after loading a save, with the saved mode, for signals whose blueprint control mode is not 0.

## Edge cases
None found.

## Evidence
Confidence: static analysis (2026-12-21)

Name: string looked up by GameManagerVC64.dll. No trace yet.

## IDA references
- `Network::cSignalComponent::NotifyControlModeChange` 0x180ae97d0
- `Network::cSignalComponent::SetInitialControlMode` 0x180ae5c00

## Open questions
- The meaning of each value.

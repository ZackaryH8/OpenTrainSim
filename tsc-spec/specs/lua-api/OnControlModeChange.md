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
Only when a saved game is loaded, for signals whose blueprint control mode is not 0. The saved mode is always 0, because
the present mode is 0 at the start and nothing in play changes it.

## Edge cases
None found.

## Evidence
Confidence: static analysis (2026-12-21)

Name: string looked up by GameManagerVC64.dll. No trace yet.

## IDA references
- `Network::cSignalComponent::NotifyControlModeChange` 0x180ae97d0
- `Network::cSignalComponent::SetInitialControlMode` 0x180ae5c00

## Open questions
- None. The modes: 0 automatic, 1 controlled, 2 controlled with call on ([signalling](../signalling.md), "Control mode").

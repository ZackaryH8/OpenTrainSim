# GetCurrentControlMode

Status: draft
Script types: signal (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Signal (`Network::cSignalComponent`; access: `Call("GetCurrentControlMode")`; IDB `Network::cSignalComponent::Lua_GetCurrentControlMode`)

## Signature
`GetCurrentControlMode() -> mode`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | number | - | mode in force now, 0 at start |

## Behaviour
The signal's present control mode, which is always 0 in play: it is only written by loading data and set back to 0 at once. Use `GetControlMode` for the blueprint's.

## Timing
Immediate.

## Edge cases
None found.

## Evidence
Confidence: static analysis (2026-12-21)

Name: registered in GameManagerVC64.dll. Trace: offered by Signal (S02 captures); no call traced.

## IDA references
- `Network::cSignalComponent::Lua_GetCurrentControlMode` 0x180ae8770

## Open questions
- None.

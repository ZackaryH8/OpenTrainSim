# GetControlMode

Status: draft
Script types: signal (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Signal (`Network::cSignalComponent`; access: `Call("GetControlMode")`; IDB `Network::cSignalComponent::Lua_GetControlMode`)

## Signature
`GetControlMode() -> mode`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | number | - | control mode from the signal's blueprint (+0x14) |

## Behaviour
The blueprint's control mode, a fixed property of the signal type.

## Timing
Immediate.

## Edge cases
Returns nothing without a blueprint.

## Evidence
Confidence: static analysis (2026-12-21)

Name: registered in GameManagerVC64.dll. Trace: offered by Signal (S02 captures); no call traced.

## IDA references
- `Network::cSignalComponent::Lua_GetControlMode` 0x180ae8680

## Open questions
- The meaning of each value.

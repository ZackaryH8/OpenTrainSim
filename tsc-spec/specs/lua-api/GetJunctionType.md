# GetJunctionType

Status: draft
Script types: signal (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Signal (`Network::cSignalComponent`; access: `Call("GetJunctionType")`; IDB `Network::cSignalComponent::Lua_GetJunctionType`)

## Signature
`GetJunctionType() -> type`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | number | - | junction type from the signal's blueprint (+0x10) |

## Behaviour
A fixed property of the signal type.

## Timing
Immediate.

## Edge cases
Returns nothing without a blueprint.

## Evidence
Confidence: static analysis (2026-12-21)

Name: registered in GameManagerVC64.dll. Trace: offered by Signal (S02 captures); no call traced.

## IDA references
- `Network::cSignalComponent::Lua_GetJunctionType` 0x180ae8860

## Open questions
- The meaning of each value.

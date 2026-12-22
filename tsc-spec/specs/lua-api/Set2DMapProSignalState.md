# Set2DMapProSignalState

Status: draft
Script types: signal (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Signal (`Network::cSignalComponent`; access: `Call("Set2DMapProSignalState")`; IDB `Network::cSignalComponent::Lua_Set2DMapProSignalState`)

## Signature
`Set2DMapProSignalState(state) -> nothing`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| state | number | integer state for the Pro 2D map |

| Return | Type | Units | Meaning |
|---|---|---|---|

## Behaviour
Stores `state` on the signal (+124). `Set2DMapSignalState` stores to a separate field (+120).

## Timing
Immediate.

## Edge cases
Ignored with `-DisableSignals`.

## Evidence
Confidence: static analysis (2026-12-21)

Name: registered in GameManagerVC64.dll. Trace: offered by Signal (S02 captures); no call traced.

## IDA references
- `Network::cSignalComponent::Lua_Set2DMapProSignalState` 0x180ae8950

## Open questions
- The meaning of each value.

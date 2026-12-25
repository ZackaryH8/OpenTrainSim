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
0 clear, 1 and 10 yellow, 2 and 11 double yellow, 3 danger; −1 (the start) leaves it to the basic state. The
[route map](../route-map.md) has the pictures. Stores `state` on the signal (+124). `Set2DMapSignalState` stores to a separate field (+120).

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
- What sets 10 and 11 apart from 1 and 2 (flashing?): the map draws them the same.

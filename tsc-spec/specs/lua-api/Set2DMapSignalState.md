# Set2DMapSignalState

Status: draft
Script types: signal (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Signal (`Network::cSignalComponent`; access: `Call("Set2DMapSignalState")`; IDB `Network::cSignalComponent::Lua_Set2DMapSignalState`)

## Signature
`Set2DMapSignalState(state) -> none documented`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| state | number | 0 go, 1 warning, 2 stop |

| Return | Type | Units | Meaning |
|---|---|---|---|

## Behaviour
What the [route map](../route-map.md) shows while the pro state is −1: green, amber, red. −1 (the start) and any
other value show the failed picture.

## Timing
(tbd)

## Edge cases
(tbd)

## Evidence
Confidence: doc
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/signalling-function-reference

Name: registered in GameManagerVC64.dll. Trace: offered by Signal (S02 captures); no call traced.

## Open questions
- None. The values are from the map's drawing code (IDA, static).

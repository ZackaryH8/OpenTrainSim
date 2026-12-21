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
| state | number | go, warning or stop |

| Return | Type | Units | Meaning |
|---|---|---|---|

## Behaviour
(tbd)

## Timing
(tbd)

## Edge cases
(tbd)

## Evidence
Confidence: doc
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/signalling-function-reference

Name: registered in GameManagerVC64.dll. Trace: offered by Signal (S02 captures); no call traced.

## Open questions
- Numeric values are not stated on the reference page.

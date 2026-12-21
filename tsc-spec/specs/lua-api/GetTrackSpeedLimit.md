# GetTrackSpeedLimit

Status: draft
Script types: signal (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Signal (`Network::cSignalComponent`; access: `Call("GetTrackSpeedLimit")`; IDB `Network::cSignalComponent::Lua_GetTrackSpeedLimit`)

## Signature
`GetTrackSpeedLimit(index) -> number`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| index | number | signal link |

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | number | m/s | track limit at the link |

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
- Arguments and returns are not traced, only that the name is offered.

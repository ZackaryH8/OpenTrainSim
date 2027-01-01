# GetWiperPairCount

Status: draft
Script types: engine (inferred, unconfirmed)
Direction: called by script
Subsystem: [windscreen-rain](../windscreen-rain.md)

## Registered by
- Cab controls (`cControlContainer`; access: `Call("GetWiperPairCount")`; IDB `cControlContainer::Lua_GetWiperPairCount`)

## Signature
`GetWiperPairCount() -> number`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | number | - | number of wiper pairs |

## Behaviour
The number of `cWiperPair`s in the vehicle's `WiperPairs`, 0 to 4 in the installed vehicles.

## Timing
(tbd)

## Edge cases
(tbd)

## Evidence
Confidence: doc
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/engine-function-reference

Name: registered in GameManagerVC64.dll. Trace: offered by Cab controls (S02 captures); no call traced.

## Open questions
- Arguments and returns are not traced, only that the name is offered.

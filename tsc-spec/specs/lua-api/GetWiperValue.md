# GetWiperValue

Status: draft
Script types: engine (inferred, unconfirmed)
Direction: called by script
Subsystem: [windscreen-rain](../windscreen-rain.md)

## Registered by
- Cab controls (`cControlContainer`; access: `Call("GetWiperValue")`; IDB `cControlContainer::Lua_GetWiperValue`)

## Signature
`GetWiperValue(index, wiper) -> number`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| index | number | wiper pair |
| wiper | number | wiper within the pair |

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | number | 0-1 | normalised animation position |

## Behaviour
The time of the animation that moves the blade (`SlaveToAnimationA` or `B` of the pair) over its length.

## Timing
(tbd)

## Edge cases
(tbd)

## Evidence
Confidence: doc
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/engine-function-reference

Name: registered in GameManagerVC64.dll. Trace: offered by Cab controls (S02 captures); no call traced.

## Open questions
- The first index of pair and blade. The compiled scripts that name one with a constant pass 0 for both.
- Arguments and returns are not traced, only that the name is offered.

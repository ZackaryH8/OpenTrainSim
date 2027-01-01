# SetWiperValue

Status: draft
Script types: engine (inferred, unconfirmed)
Direction: called by script
Subsystem: [windscreen-rain](../windscreen-rain.md)

## Registered by
- Cab controls (`cControlContainer`; access: `Call("SetWiperValue")`; IDB `cControlContainer::Lua_SetWiperValue`)

## Signature
`SetWiperValue(index, wiper, value) -> none documented`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| index | number | wiper pair |
| wiper | number | wiper within the pair |
| value | number | normalised position |

| Return | Type | Units | Meaning |
|---|---|---|---|

## Behaviour
Stores a position for the blade, held within 0 to 1. It does not move the animation. Pairs and blades count from 0.

## Timing
Until the next update.

## Edge cases
If the blade has an animation, the next update stores that one's position again. So it only lasts for blades without.

## Evidence
Confidence: static (IDA) and doc
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/engine-function-reference

Name: registered in GameManagerVC64.dll. Trace: offered by Cab controls (S02 captures); no call traced. Read in IDA: 0x180baea90.

## Open questions
- Arguments and returns are not traced, only that the name is offered.

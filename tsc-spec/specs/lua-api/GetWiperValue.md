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
The stored position of the blade. Each update stores the time of its animation (`SlaveToAnimationA` or `B` of the pair) over its
length. Pairs and blades count from 0.

## Timing
At once.

## Edge cases
A blade other than 0 or 1 returns nothing. A blade without an animation keeps what was stored last.

## Evidence
Confidence: static (IDA) and doc
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/engine-function-reference

Name: registered in GameManagerVC64.dll. Trace: offered by Cab controls (S02 captures); no call traced. Read in IDA: 0x180bae870.

## Open questions
- Arguments and returns are not traced, only that the name is offered.

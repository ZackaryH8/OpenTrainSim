# GetWiperValue

Status: draft
Script types: engine (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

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
(tbd)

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

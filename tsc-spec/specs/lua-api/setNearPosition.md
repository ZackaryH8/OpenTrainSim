# setNearPosition

Status: draft
Script types: ? (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Position/orientation (`cPosOri`; access: `Call("setNearPosition")`; IDB `cPosOri::Lua_setNearPosition`)

## Signature
`setNearPosition(x, y, z) -> none documented`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| x | number | m |
| y | number | m |
| z | number | m |

| Return | Type | Units | Meaning |
|---|---|---|---|

## Behaviour
Sets the position in the same camera-tile frame as getNearPosition.

## Timing
(tbd)

## Edge cases
(tbd)

## Evidence
Confidence: doc
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/signalling-function-reference

Name: registered in GameManagerVC64.dll. Trace: offered by Position/orientation (S02 captures); no call traced.

## Open questions
- Arguments and returns are not traced, only that the name is offered.

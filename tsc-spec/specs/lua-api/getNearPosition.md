# getNearPosition

Status: draft
Script types: ? (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Position/orientation (`cPosOri`; access: `Call("getNearPosition")`; IDB `cPosOri::Lua_getNearPosition`)

## Signature
`getNearPosition() -> number, number, number`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | number | m | x |
| 2 | number | m | y |
| 3 | number | m | z |

## Behaviour
Position relative to a moving origin centred on the camera's current tile.

The IDA implementation resolves a named position/orientation component on the caller, asks that
component for its position, and pushes three numeric results. It returns no values if that
component cannot be resolved. The exact transform and origin calculation still need tracing; the
viewer currently approximates this with the vehicle's world position (Q30).

## Timing
(tbd)

## Edge cases
(tbd)

## Evidence
Confidence: static analysis + doc
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/engine-function-reference
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/signalling-function-reference

Name: registered in GameManagerVC64.dll. Trace: offered by Position/orientation (S02 captures); no call traced.

## Open questions
- Arguments and returns are not traced, only that the name is offered.

# AddTime

Status: draft
Script types: engine/scenery (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Animated model (`cAnimObjectRender`; access: `Call("AddTime")`; IDB `cAnimObjectRender::Lua_AddTime`)

## Signature
`AddTime(name, time) -> number`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| name | string | animation name |
| time | number | s, positive or negative |

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | number | s | time remaining in the animation |

## Behaviour
(tbd)

## Timing
(tbd)

## Edge cases
(tbd)

## Evidence
Confidence: doc
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/engine-function-reference
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/signalling-function-reference

Name: registered in GameManagerVC64.dll. Trace: offered by Animated model (S02 captures); no call traced.

## Open questions
- Arguments and returns are not traced, only that the name is offered.

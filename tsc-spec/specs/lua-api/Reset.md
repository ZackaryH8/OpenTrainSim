# Reset

Status: draft
Script types: engine/scenery (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Animated model (`cAnimObjectRender`; access: `Call("Reset")`; IDB `cAnimObjectRender::Lua_Reset`)

## Signature
`Reset(name) -> none documented`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| name | string | animation name |

| Return | Type | Units | Meaning |
|---|---|---|---|

## Behaviour
Resets the animation.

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
- The docs' syntax line for Reset is a copy of ActivateNode; the argument list here follows their argument table.

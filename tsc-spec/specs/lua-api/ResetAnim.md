# ResetAnim

Status: stub
Script types: scenario? (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Scenario-placed animated model (`cScenarioAnimRender`; access: `Call("ResetAnim")`; IDB `cAnimObjectRender::Lua_Reset`)

## Signature
`ResetAnim(name) -> none documented`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| name | string | animation name |

| Return | Type | Units | Meaning |
|---|---|---|---|

## Behaviour
Same implementation as Reset in the binary, so its documented signature should apply.

## Timing
(tbd)

## Edge cases
(tbd)

## Evidence
Confidence: inferred
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/engine-function-reference
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/signalling-function-reference

Name: registered in GameManagerVC64.dll. No trace yet.

## Open questions
- Confirm against a trace (S02).

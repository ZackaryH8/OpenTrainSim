# PlayAnim

Status: stub
Script types: scenario? (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Scenario-placed animated model (`cScenarioAnimRender`; access: `Call("PlayAnim")`; IDB `cScenarioAnimRender::Lua_PlayAnim`)

## Signature
`PlayAnim(name, loop, speed) -> none documented`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| name | string | animation |
| loop | number | 0 = play once |
| speed | number | 1.0 = normal |

| Return | Type | Units | Meaning |
|---|---|---|---|

## Behaviour
Argument meanings come from one commented example call.

## Timing
(tbd)

## Edge cases
(tbd)

## Evidence
Confidence: usage
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/scenario-function-reference

Name: registered in GameManagerVC64.dll. No trace yet.

## Open questions
- Confirm against a trace (S02).

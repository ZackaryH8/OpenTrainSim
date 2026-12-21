# ActivateNode

Status: draft
Script types: engine/scenery | scenario? (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Model nodes (any rendered object) (`cSceneryRender`; access: `Call("ActivateNode")`; IDB `cSceneryRender::Lua_ActivateNode`)
- Animated model (`cAnimObjectRender`; access: `Call("ActivateNode")`; IDB `cSceneryRender::Lua_ActivateNode`)
- Scenario-placed animated model (`cScenarioAnimRender`; access: `Call("ActivateNode")`; IDB `cSceneryRender::Lua_ActivateNode`)

## Signature
`ActivateNode(name, activate) -> none documented`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| name | string | node name, "all" = every node |
| activate | number | 1 = show, 0 = hide |

| Return | Type | Units | Meaning |
|---|---|---|---|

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

Name: registered in GameManagerVC64.dll. Trace: offered by Animated model; Model nodes (any rendered object) (S02 captures); no call traced.

## Open questions
- Arguments and returns are not traced, only that the name is offered.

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
- Works on the renderer of the object the call reaches. `Call("ActivateNode", ...)` is the vehicle's own model;
  `Call("<child>:ActivateNode", ...)` is that child's own renderer, so every child with a model has its own
  node flags (the AP Class 365 drives its `lights` and `ExtStatusLights` children this way). Cab and exterior
  children alike (`cSceneryRender::Lua_ActivateNode`, 0x1808e7450).
- `name` "all" sets every node's flag (`cNodeFlags::SetAll`, 0x1809f1070); otherwise the node is looked up by name
  (`cNodeFlags::FindNode`, 0x1809f10b0) and its flag set (`cNodeFlags::SetNode`, 0x1809f1050). A flag is per node:
  children are not touched. Unknown names do nothing.
- A name that starts with `mini_theatre_` takes a different path (texture-set text), not traced here.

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

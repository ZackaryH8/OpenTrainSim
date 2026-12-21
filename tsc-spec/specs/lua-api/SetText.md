# SetText

Status: stub
Script types: engine/scenery | scenario? (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Model nodes (any rendered object) (`cSceneryRender`; access: `Call("SetText")`; IDB `cSceneryRender::Lua_SetText`)
- Animated model (`cAnimObjectRender`; access: `Call("SetText")`; IDB `cSceneryRender::Lua_SetText`)
- Scenario-placed animated model (`cScenarioAnimRender`; access: `Call("SetText")`; IDB `cSceneryRender::Lua_SetText`)

## Signature
`SetText(text, set) -> none documented`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| text | string | new text |
| set | number | 0 = primary, 1 = secondary |

| Return | Type | Units | Meaning |
|---|---|---|---|

## Behaviour
(tbd)

## Timing
(tbd)

## Edge cases
(tbd)

## Evidence
Confidence: usage
- community TypeScript typings for the RailWorks API (local copy; origin URL not recorded)

Name: registered in GameManagerVC64.dll. Trace: offered by Animated model; Model nodes (any rendered object) (S02 captures); no call traced.

## Open questions
- Arguments and returns are not traced, only that the name is offered.

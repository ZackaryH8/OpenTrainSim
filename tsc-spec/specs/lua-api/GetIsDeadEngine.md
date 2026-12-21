# GetIsDeadEngine

Status: draft
Script types: engine (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Engine (adds to rail vehicle) (`cEngine`; access: `Call("GetIsDeadEngine")`; IDB `cEngine::Lua_GetIsDeadEngine`)

## Signature
`GetIsDeadEngine() -> boolean`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | boolean | - | true if the engine is disabled |

## Behaviour
(tbd)

## Timing
(tbd)

## Edge cases
(tbd)

## Evidence
Confidence: doc
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/engine-function-reference
- community TypeScript typings for the RailWorks API (local copy; origin URL not recorded)

Name: registered in GameManagerVC64.dll. Trace: offered by Engine (adds to rail vehicle) (S02 captures); no call traced.

## Open questions
- Docs say true, the typings compare with 1; confirm the returned Lua type.

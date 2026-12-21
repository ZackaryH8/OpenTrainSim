# GetIsEngineWithKey

Status: draft
Script types: engine (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Engine (adds to rail vehicle) (`cEngine`; access: `Call("GetIsEngineWithKey")`; IDB `cEngine::Lua_GetIsEngineWithKey`)

## Signature
`GetIsEngineWithKey() -> boolean`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | boolean | - | true if this is the engine the player controls |

## Behaviour
*Static* (`cEngine::Lua_GetIsEngineWithKey`, 0x180bcb450): true when this engine is the one the consist
holds as its key engine (the cab the player sits in); 0 otherwise or without a consist. The result is pushed with
the same call that pushes numbers, so scripts get 1 or 0, never a boolean (scripts test `== 1`).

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
- Which engine is the key engine of a consist after a cab change or an AI handover.

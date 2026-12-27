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
*Static* (`cEngine::Lua_GetIsDeadEngine` 0x180bcb5b0): 1 when the engine's `DisabledEngine` is set, else 0. The scenario file
gives it for each `cEngine` (2 of the 278 engines in one ECML scenario have it). It also silences the engine
([sound-train.md](../sound-train.md)).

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
None known.

# GetFireboxMass

Status: draft
Script types: engine (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Engine (adds to rail vehicle) (`cEngine`; access: `Call("GetFireboxMass")`; IDB `cEngine::Lua_GetFireboxMass`)

## Signature
`GetFireboxMass() -> number`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | number | 0-1 | firebox mass as a proportion of maximum |

## Behaviour
(tbd)

## Timing
(tbd)

## Edge cases
(tbd)

## Evidence
Confidence: doc
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/engine-function-reference

Name: registered in GameManagerVC64.dll. Trace: offered by Engine (adds to rail vehicle) (S02 captures); no call traced.

## Open questions
- Arguments and returns are not traced, only that the name is offered.

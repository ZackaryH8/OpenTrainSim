# SetPowerProportion

Status: draft
Script types: engine (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Engine (adds to rail vehicle) (`cEngine`; access: `Call("SetPowerProportion")`; IDB `cEngine::Lua_SetPowerProportion`)

## Signature
`SetPowerProportion(index, value) -> none documented`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| index | number | power unit, -1 = all |
| value | number | 0-1, proportion of normal output |

| Return | Type | Units | Meaning |
|---|---|---|---|

## Behaviour
For diesel power units.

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

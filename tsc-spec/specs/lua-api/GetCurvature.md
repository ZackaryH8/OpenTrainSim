# GetCurvature

Status: draft
Script types: engine | engine/wagon (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Rail vehicle (all) (`cRailVehicle`; access: `Call("GetCurvature")`; IDB `cRailVehicle::Lua_GetCurvature`)
- Engine (adds to rail vehicle) (`cEngine`; access: `Call("GetCurvature")`; IDB `cRailVehicle::Lua_GetCurvature`)

## Signature
`GetCurvature() -> number`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | number | m^-1 (as documented) | curve at the front of the consist |

## Behaviour
(tbd)

## Timing
(tbd)

## Edge cases
(tbd)

## Evidence
Confidence: doc
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/engine-function-reference

Name: registered in GameManagerVC64.dll. Trace: offered by Engine (adds to rail vehicle); Rail vehicle (all) (S02 captures); no call traced.

## Open questions
- Docs call the value a radius but give its unit as metres^-1; confirm whether it is radius or curvature (1/R).

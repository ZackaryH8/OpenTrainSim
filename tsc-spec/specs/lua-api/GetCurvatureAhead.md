# GetCurvatureAhead

Status: draft
Script types: engine | engine/wagon (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Rail vehicle (all) (`cRailVehicle`; access: `Call("GetCurvatureAhead")`; IDB `cRailVehicle::Lua_GetCurvatureAhead`)
- Engine (adds to rail vehicle) (`cEngine`; access: `Call("GetCurvatureAhead")`; IDB `cRailVehicle::Lua_GetCurvatureAhead`)

## Signature
`GetCurvatureAhead(displacement) -> number`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| displacement | number | m, positive = ahead of the front, negative = behind the rear |

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | number | m^-1 (as documented) | positive = curves right, negative = curves left, relative to vehicle facing |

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

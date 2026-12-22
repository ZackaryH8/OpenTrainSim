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
Curvature (1 / radius, so m^-1) of the curve under the vehicle's **own** front follower, not the consist's;
0 on straights; positive to the right of the way the vehicle faces. An optional index argument picks the
follower (0 front, the default).

## Timing
(tbd)

## Edge cases
(tbd)

## Evidence
Confidence: doc; behaviour from static analysis (2026-12-21)
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/engine-function-reference

Name: registered in GameManagerVC64.dll. Trace: offered by Engine (adds to rail vehicle); Rail vehicle (all) (S02 captures); no call traced.

## Open questions
- No call traced.

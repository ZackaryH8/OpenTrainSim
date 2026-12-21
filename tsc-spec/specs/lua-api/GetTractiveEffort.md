# GetTractiveEffort

Status: draft
Script types: engine | engine/wagon (inferred, unconfirmed)
Direction: called by script
Subsystem: [physics](../physics.md)

## Registered by
- Rail vehicle (all) (`cRailVehicle`; access: `Call("GetTractiveEffort")`; IDB `cRailVehicle::Lua_GetTractiveEffort`)
- Engine (adds to rail vehicle) (`cEngine`; access: `Call("GetTractiveEffort")`; IDB `cRailVehicle::Lua_GetTractiveEffort`)

## Signature
`GetTractiveEffort() -> number`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | number | proportion | force in use / maximum force, signed; not 0-100 as documented |

## Behaviour
Returns the force in use divided by the maximum force from the vehicle blueprint. The sign follows
the way the vehicle faces, as in `GetSpeed`.

## Timing
Any time.

## Edge cases
Full throttle need not give 1: the Class 375 reads 0.629465 from rest (physics.md, Traction).
0 when coasting or braking; can be -0. A vehicle that is not an engine returns 0 (*static*).

## Evidence
Confidence: traced
- `capture-20261218-221716` (Class 375, 29,394 calls): `tq args ... GetTractiveEffort --ret`, `tq series ... GetTractiveEffort:ret`.
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/engine-function-reference

Name: registered in GameManagerVC64.dll. Traced on one train only.

## Open questions
- Docs list it as engine-only, but the game registers it for all rail vehicles.
- Diesel-electric vehicles: not traced.

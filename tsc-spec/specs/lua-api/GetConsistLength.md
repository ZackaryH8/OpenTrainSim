# GetConsistLength

Status: draft
Script types: engine | engine/wagon (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Rail vehicle (all) (`cRailVehicle`; access: `Call("GetConsistLength")`; IDB `cRailVehicle::Lua_GetConsistLength`)
- Engine (adds to rail vehicle) (`cEngine`; access: `Call("GetConsistLength")`; IDB `cRailVehicle::Lua_GetConsistLength`)

## Signature
`GetConsistLength() -> number`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | number | m | consist length |

## Behaviour
*Static* (`cRailVehicle::Lua_GetConsistLength`, 0x180c11520): calls a virtual length function on the vehicle's
physics side (vtable +512) and returns the number in metres. Returns nothing (no value) without a vehicle. The engine
adds up the distance between each vehicle's couplers (`FrontPivotX` to `BackPivotX`). Only signal scripts
in the stock content call it; the Class 375 logs its length in `OnLengthChange` (60.61 m for three cars).

## Timing
(tbd)

## Edge cases
(tbd)

## Evidence
Confidence: doc
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/engine-function-reference

Name: registered in GameManagerVC64.dll. Trace: offered by Engine (adds to rail vehicle); Rail vehicle (all) (S02 captures); no call traced.

## Open questions
- What the game's length includes (coupler gaps). Unchecked against a capture.

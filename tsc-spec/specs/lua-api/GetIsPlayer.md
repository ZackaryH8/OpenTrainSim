# GetIsPlayer

Status: draft
Script types: engine | engine/wagon (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Rail vehicle (all) (`cRailVehicle`; access: `Call("GetIsPlayer")`; IDB `cRailVehicle::Lua_GetIsPlayer`)
- Engine (adds to rail vehicle) (`cEngine`; access: `Call("GetIsPlayer")`; IDB `cRailVehicle::Lua_GetIsPlayer`)

## Signature
`GetIsPlayer() -> number`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | number | - | 1 = player controlled, 0 = AI |

## Behaviour
*Static* (`cRailVehicle::Lua_GetIsPlayer`, 0x180c10e30): the flag belongs to the vehicle's consist, so every
vehicle of the player's consist returns 1 and an AI consist returns 0. A vehicle with no consist returns 0.
Pushed as a number (the same push as `GetConsistType`), never a boolean: scripts test `== 1`.

## Timing
(tbd)

## Edge cases
(tbd)

## Evidence
Confidence: doc
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/engine-function-reference

Name: registered in GameManagerVC64.dll. Trace: offered by Engine (adds to rail vehicle); Rail vehicle (all) (S02 captures); no call traced.

## Open questions
- Capture shows 1 for the 375; no AI consist traced.

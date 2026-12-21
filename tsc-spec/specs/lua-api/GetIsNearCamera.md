# GetIsNearCamera

Status: draft
Script types: engine | engine/wagon (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Rail vehicle (all) (`cRailVehicle`; access: `Call("GetIsNearCamera")`; IDB `cRailVehicle::Lua_GetIsNearCamera`)
- Engine (adds to rail vehicle) (`cEngine`; access: `Call("GetIsNearCamera")`; IDB `cRailVehicle::Lua_GetIsNearCamera`)

## Signature
`GetIsNearCamera() -> boolean`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | boolean | - | true if the camera is within 4 km |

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
- Arguments and returns are not traced, only that the name is offered.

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
| 1 | number | - | 1 if the camera is near the consist, else 0 |

## Behaviour
*Static* (`cConsist::IsNearCamera` 0x180c2e390): 1 when the tile (1024 m) of the vehicle's consist is at most 4 tiles from the
camera's on both axes, so the same for all its vehicles; 0 otherwise or without a consist. Pushed as a number.
Packs do their work for AI trains only then: the AP Class 317 leaves every lamp node as its model has it, lit, until it is 1.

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

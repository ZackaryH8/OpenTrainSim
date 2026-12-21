# GetCurrentSpeedLimit

Status: draft
Script types: engine | engine/wagon (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Rail vehicle (all) (`cRailVehicle`; access: `Call("GetCurrentSpeedLimit")`; IDB `cRailVehicle::Lua_GetCurrentSpeedLimit`)
- Engine (adds to rail vehicle) (`cEngine`; access: `Call("GetCurrentSpeedLimit")`; IDB `cRailVehicle::Lua_GetCurrentSpeedLimit`)

## Signature
`GetCurrentSpeedLimit(component) -> number, number`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| component | number | optional, 0 = single combined limit (default), 1 = separate limits |

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | number | m/s (unit assumed from GetNextSpeedLimit) | combined limit, or track limit if component = 1 |
| 2 | number | m/s (same assumption) | signal limit, only if component = 1 |

## Behaviour
The combined limit equals min(track, signal).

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

# GetNextSpeedLimit

Status: draft
Script types: engine | engine/wagon (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Rail vehicle (all) (`cRailVehicle`; access: `Call("GetNextSpeedLimit")`; IDB `cRailVehicle::Lua_GetNextSpeedLimit`)
- Engine (adds to rail vehicle) (`cEngine`; access: `Call("GetNextSpeedLimit")`; IDB `cRailVehicle::Lua_GetNextSpeedLimit`)

## Signature
`GetNextSpeedLimit(direction, minDistance, maxDistance) -> number, number, number`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| direction | number | optional, 0 = forwards (default), 1 = backwards |
| minDistance | number | optional, m, default 0 |
| maxDistance | number | optional, m, default 10000 |

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | number | - | -1 = nothing found, 0 = end of track, 1 = unsigned track limit, 2 = signed track limit, 3 = see open questions |
| 2 | number | m/s | limit |
| 3 | number | m | distance to limit |

## Behaviour
A result within 1 cm of minDistance is ignored. When iterating, if the distance repeats, add 1 cm to the next minDistance.

## Timing
(tbd)

## Edge cases
(tbd)

## Evidence
Confidence: doc
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/engine-function-reference
- community TypeScript typings for the RailWorks API (local copy; origin URL not recorded)

Name: registered in GameManagerVC64.dll. Trace: offered by Engine (adds to rail vehicle); Rail vehicle (all) (S02 captures); no call traced.

## Open questions
- Type 3: the docs say "track speed limit", the community typings say signal limit.

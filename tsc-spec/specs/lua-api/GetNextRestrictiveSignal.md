# GetNextRestrictiveSignal

Status: draft
Script types: engine | engine/wagon (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Rail vehicle (all) (`cRailVehicle`; access: `Call("GetNextRestrictiveSignal")`; IDB `cRailVehicle::Lua_GetNextRestrictiveSignal`)
- Engine (adds to rail vehicle) (`cEngine`; access: `Call("GetNextRestrictiveSignal")`; IDB `cRailVehicle::Lua_GetNextRestrictiveSignal`)

## Signature
`GetNextRestrictiveSignal(direction, minDistance, maxDistance) -> number, number, number, number`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| direction | number | optional, 0 = forwards (default), 1 = backwards |
| minDistance | number | optional, m, default 0 |
| maxDistance | number | optional, m, default 10000 |

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | number | - | -1 = nothing found, 0 = end of track, >0 = signal found |
| 2 | number | - | basic state, -1 = invalid, 1 = warning, 2 = red |
| 3 | number | m | distance to signal |
| 4 | number | - | 2D map pro state, -1 = invalid, 1 = yellow, 2 = double yellow, 3 = red, 10 = flashing yellow, 11 = flashing double yellow |

## Behaviour
A result within 1 cm of minDistance is ignored. When iterating, if the distance repeats, add 1 cm to the next minDistance.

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

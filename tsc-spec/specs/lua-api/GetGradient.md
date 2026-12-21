# GetGradient

Status: draft
Script types: engine | engine/wagon (inferred, unconfirmed)
Direction: called by script
Subsystem: [Train physics](../physics.md)

## Registered by
- Rail vehicle (all) (`cRailVehicle`; access: `Call("GetGradient")`; IDB `cRailVehicle::Lua_GetGradient`)
- Engine (adds to rail vehicle) (`cEngine`; access: `Call("GetGradient")`; IDB `cRailVehicle::Lua_GetGradient`)

## Signature
`GetGradient([index]) -> number`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| 1 | integer, optional | Which part of the vehicle to read, probably the bogie; 0 if left out. Negative values count as 0 and large ones are limited (static analysis) |

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | number | % | gradient of the track. **Negative when the consist's front points uphill** |

## Behaviour
- In percent: 1.075 is 1 in 93. The HUD shows the same figure without the sign, to one decimal place.
- The sign belongs to the consist, not to the vehicle or its movement. All three cars of a Class 166 gave
  the same sign although the end cars face opposite ways, and it did not change when the train rolled back.
- Cars report the gradient at slightly different places: -1.0753 and -1.0709 at the same moment.
- The value changes in small steps along the track, and passes smoothly from one slope to the next.

The physics works out its own slope from the axle heights and does not depend on this value
(see [Gradient](../physics.md)).

## Timing
(tbd)

## Edge cases
(tbd)

## Evidence
Confidence: doc
Traced: unit, sign, all cars.
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/engine-function-reference

Name: registered in GameManagerVC64.dll. Trace: `capture-20261218-232552`, 12,601 calls from the
Class 156, no argument, all 0 (level track);
`physics-gradient-c166-20261219`, Class 166, -1.0814 to 0.5164.

## Open questions
- The optional argument has not been tried.

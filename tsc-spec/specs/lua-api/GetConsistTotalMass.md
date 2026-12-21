# GetConsistTotalMass

Status: draft
Script types: engine | engine/wagon (inferred, unconfirmed)
Direction: called by script
Subsystem: [Train physics](../physics.md)

## Registered by
- Rail vehicle (all) (`cRailVehicle`; access: `Call("GetConsistTotalMass")`; IDB `cRailVehicle::Lua_GetConsistTotalMass`)
- Engine (adds to rail vehicle) (`cEngine`; access: `Call("GetConsistTotalMass")`; IDB `cRailVehicle::Lua_GetConsistTotalMass`)

## Signature
`GetConsistTotalMass() -> number`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | number | **t** (public docs say kg) | whole consist mass including cargo |

## Behaviour
Adds up the current mass of every vehicle in the consist. A two-car Class 156 with blueprint masses
of 39.5 + 39.5 returned 79.90; the extra 0.9 is probably its load.

## Timing
Worked out on each call (static analysis). It varied by less than 0.001 over 98 s.

## Edge cases
(tbd)

## Evidence
Confidence: trace (value and unit), doc (meaning)
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/engine-function-reference

Name: registered in GameManagerVC64.dll. Trace: `capture-20261218-232552`,
754 calls from the Class 156.

## Open questions
- What makes up the extra 0.9 t?

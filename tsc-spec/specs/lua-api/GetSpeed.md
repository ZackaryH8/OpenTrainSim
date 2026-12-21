# GetSpeed

Status: draft
Script types: engine | engine/wagon (inferred, unconfirmed)
Direction: called by script
Subsystem: [physics](../physics.md)

## Registered by
- Rail vehicle (all) (`cRailVehicle`; access: `Call("GetSpeed")`; IDB `cRailVehicle::Lua_GetSpeed`)
- Engine (adds to rail vehicle) (`cEngine`; access: `Call("GetSpeed")`; IDB `cRailVehicle::Lua_GetSpeed`)

## Signature
`GetSpeed() -> number`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | number | m/s | speed along the vehicle, negative when moving against its own forward direction |

## Behaviour
Returns the speed of this vehicle: the length of its velocity, signed by the way the vehicle faces.
Two vehicles facing opposite ways return opposite signs.

## Timing
Any time. The value changes about 60 times per second, so faster updates can read it twice.

## Edge cases
At rest it is small but not 0 (0.0003 to 0.002 m/s seen). Use a threshold. Exactly 0 before the
first running tick.

## Evidence
Confidence: traced
- `capture-20261218-221716` (Class 375, 29,394 calls): `tq args ... GetSpeed --ret`, `tq series ... GetSpeed:ret`.
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/engine-function-reference

Name: registered in GameManagerVC64.dll. Traced on one train only.

## Open questions
- Precision: more than the 6 decimals `tq` prints; stored as a 32-bit float (*static*).

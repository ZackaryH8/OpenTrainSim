# GetAcceleration

Status: draft
Script types: engine | engine/wagon (inferred, unconfirmed)
Direction: called by script
Subsystem: [physics](../physics.md)

## Registered by
- Rail vehicle (all) (`cRailVehicle`; access: `Call("GetAcceleration")`; IDB `cRailVehicle::Lua_GetAcceleration`)
- Engine (adds to rail vehicle) (`cEngine`; access: `Call("GetAcceleration")`; IDB `cRailVehicle::Lua_GetAcceleration`)

## Signature
`GetAcceleration() -> number`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | number | m/s² | acceleration of the whole consist, averaged over 5 ticks |

## Behaviour
Returns the mean change of consist speed per second over the last 5 ticks. All vehicles of the
train return the same value and sign, whichever way they face.
The speed is the consist driver's (consist.md "Speeds"). Without a driver, the last value is kept
(*static*; it also updates only in vehicle mode 32).

## Timing
Any time. Updated once per running tick.

## Edge cases
Noisy at constant power, because physics steps and ticks do not line up (likely cause).
About 0 at rest.

## Evidence
Confidence: traced
- `capture-20261218-221716` (Class 375, 29,394 calls): `tq args ... GetAcceleration --ret`, `tq series ... GetAcceleration:ret`.
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/engine-function-reference

Name: registered in GameManagerVC64.dll. Traced on one train only.

## Open questions
- Which vehicle or direction sets the sign: in the capture it matched the driven end.

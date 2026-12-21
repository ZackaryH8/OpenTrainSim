# SetBrakeFailureValue

Status: draft
Script types: engine | engine/wagon (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Rail vehicle (all) (`cRailVehicle`; access: `Call("SetBrakeFailureValue")`; IDB `cRailVehicle::Lua_SetBrakeFailureValue`)
- Engine (adds to rail vehicle) (`cEngine`; access: `Call("SetBrakeFailureValue")`; IDB `cRailVehicle::Lua_SetBrakeFailureValue`)

## Signature
`SetBrakeFailureValue(name, value) -> none documented`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| name | string | BRAKE_FADE (proportion of brake power lost) or BRAKE_LOCK (proportion of max force the brake is stuck at) |
| value | number | depends on the failure type |

| Return | Type | Units | Meaning |
|---|---|---|---|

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

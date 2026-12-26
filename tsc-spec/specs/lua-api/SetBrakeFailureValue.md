# SetBrakeFailureValue

Status: draft
Script types: engine | engine/wagon (inferred, unconfirmed)
Direction: called by script
Subsystem: brakes

## Registered by
- Rail vehicle (all) (`cRailVehicle`; access: `Call("SetBrakeFailureValue")`; IDB `cRailVehicle::Lua_SetBrakeFailureValue`)
- Engine (adds to rail vehicle) (`cEngine`; access: `Call("SetBrakeFailureValue")`; IDB `cRailVehicle::Lua_SetBrakeFailureValue`)

## Signature
`SetBrakeFailureValue(name, value) -> none documented`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| name | string | `BRAKE_FADE` (proportion of brake power lost) or `BRAKE_LOCK` (proportion of max force the brake is stuck at); any case |
| value | number | 0 to 1; not clamped |

| Return | Type | Units | Meaning |
|---|---|---|---|

## Behaviour
Stores the value in the vehicle's train brake (0x180bea370); the loco brake is not touched. Every step the brake force
is `max(max(cylinder, hand brake) · (1 - fade), full force · lock)`: fade weakens the hand brake too, not the lock.
See [brakes.md](../brakes.md), "Hand brake, fade and lock".

## Timing
From the next brake step; the value stays until it is set again.

## Edge cases
Any other name does nothing.

## Evidence
Confidence: doc; behaviour read in IDA
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/engine-function-reference

Name: registered in GameManagerVC64.dll. Trace: offered by Engine (adds to rail vehicle); Rail vehicle (all) (S02 captures); no call traced.

## Open questions
- Not traced, only that the name is offered.

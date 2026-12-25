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
The combined limit equals min over every speed-limit property the follower is currently under (track limits, speed-limit signs
and signal limits), not only the two returned with `component` 1. With `component` non-zero the two returns are the lowest
track limit (property type 7, `cTrackNetworkSpeedLimit`) then the lowest signal limit (property type 5; inferred to be the signal
speed). Stored limits are in mph (unit flag 0) or km/h (flag 1) and are converted to m/s with 0.44704 / 0.27778.
`NetworkProperties::GetLineSpeedLimitLowest` (0x1811b9a80) does the work; its enumerator visitor is at 0x1811ba770.

## Timing
(tbd)

## Edge cases
When no limit applies every result stays at its initial value, FLT_MAX (3.4028235e38 m/s), for the combined value and for each
of the two component values. It is not clamped to a smaller number, so a script comparing against it sees a huge float.

## Evidence
Confidence: doc
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/engine-function-reference

Name: registered in GameManagerVC64.dll. Trace: offered by Engine (adds to rail vehicle); Rail vehicle (all) (S02 captures); no call traced.

## Open questions
- Not traced in a running game: the FLT_MAX default and the property type 5 meaning come from reading the code.

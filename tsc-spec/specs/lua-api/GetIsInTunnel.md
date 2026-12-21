# GetIsInTunnel

Status: draft
Script types: engine | engine/wagon (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Rail vehicle (all) (`cRailVehicle`; access: `Call("GetIsInTunnel")`; IDB `cRailVehicle::Lua_GetIsInTunnel`)
- Engine (adds to rail vehicle) (`cEngine`; access: `Call("GetIsInTunnel")`; IDB `cRailVehicle::Lua_GetIsInTunnel`)

## Signature
`GetIsInTunnel() -> boolean`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | boolean | - | true if in a tunnel |

## Behaviour
(tbd)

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
- Docs say true/false, the typings compare with 1; confirm the returned Lua type.

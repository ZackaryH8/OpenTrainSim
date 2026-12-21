# GetRVNumber

Status: draft
Script types: engine | engine/wagon (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Rail vehicle (all) (`cRailVehicle`; access: `Call("GetRVNumber")`; IDB `cRailVehicle::Lua_GetRVNumber`)
- Engine (adds to rail vehicle) (`cEngine`; access: `Call("GetRVNumber")`; IDB `cRailVehicle::Lua_GetRVNumber`)

## Signature
`GetRVNumber() -> string`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | string | - | rail vehicle number (string per typings) |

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
- Arguments and returns are not traced, only that the name is offered.

# SetRVNumber

Status: draft
Script types: engine | engine/wagon (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Rail vehicle (all) (`cRailVehicle`; access: `Call("SetRVNumber")`; IDB `cRailVehicle::Lua_SetRVNumber`)
- Engine (adds to rail vehicle) (`cEngine`; access: `Call("SetRVNumber")`; IDB `cRailVehicle::Lua_SetRVNumber`)

## Signature
`SetRVNumber(number) -> none documented`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| number | string | new vehicle number (string per typings) |

| Return | Type | Units | Meaning |
|---|---|---|---|

## Behaviour
Sets the number `GetRVNumber` returns and pushes the same string to the vehicle's `PrimaryText`, as
when the vehicle is first given its number (consist.md, `SetRVNumber` / `InitNodeLightsAndNumberText`).
Also used to change destination boards.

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

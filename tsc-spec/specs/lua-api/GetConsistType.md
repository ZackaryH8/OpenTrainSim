# GetConsistType

Status: draft
Script types: engine | engine/wagon | level crossing | signal (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Signal (`Network::cSignalComponent`; access: `Call("GetConsistType")`; IDB `Network::cSignalComponent::Lua_GetConsistType`)
- Level crossing (`Network::cLevelCrossingComponent`; access: `Call("GetConsistType")`; IDB `Network::cLevelCrossingComponent::Lua_GetConsistType`)
- Rail vehicle (all) (`cRailVehicle`; access: `Call("GetConsistType")`; IDB `cRailVehicle::Lua_GetConsistType`)
- Engine (adds to rail vehicle) (`cEngine`; access: `Call("GetConsistType")`; IDB `cRailVehicle::Lua_GetConsistType`)

## Signature
`GetConsistType() -> number`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | number | - | The SDK documents 0 special, 1 light engine, 2 express passenger, 3 stopping passenger, 4 high speed freight, 5 express freight, 6 standard freight, 7 low speed freight, 8 other freight, 9 empty stock, 10 international. The game's own enum (`kConsist::eConsistType`, table 0x181620A60) is: PassengerRegional 0, Fast 1, Intercity 2, International 3, Commuter 4, PassengerScrap 5, FreightCoal 6, Gravel 7, Oil 8, Wood 9, Paper 10, Livestock 11, NuclearFlask 12, Container 13, FreightScrap 14, Preserved 15, Custom1..8 16..23, DoNotSpawn -1; see signalling.md for what was traced |

## Behaviour
*Static* (`cRailVehicle::Lua_GetConsistType`, 0x180c13120): the consist's type number (consist object
virtual at +184), or 0 when the vehicle has no consist. The blueprint property is `ConsistType` (names
`eConsistTypePassengerRegional` ... in the string table); a train made from a vehicle list has none, so the
engine returns 0.

## Timing
In signal scripts, documented as safe only while handling a consist pass.

## Edge cases
(tbd)

## Evidence
Confidence: doc
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/engine-function-reference
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/signalling-function-reference

Name: registered in GameManagerVC64.dll. Trace: offered by Engine (adds to rail vehicle); Level crossing; Rail vehicle (all); Signal (S02 captures); no call traced.

## Open questions
- The mapping from the `eConsistType...` names to the documented numbers 0-10.

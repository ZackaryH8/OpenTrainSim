# GetConsistType

Status: draft
Script types: engine | engine/wagon | level crossing | signal 
Direction: called by script
Subsystem: [signalling](../signalling.md)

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
| 1 | number | - | 0 special, 1 light engine, 2 express passenger, 3 stopping passenger, 4 high speed freight, 5 express freight, 6 standard freight, 7 low speed freight, 8 other freight, 9 empty stock, 10 international |

## Behaviour
The `ServiceClass` that the scenario gives the train's driver (`eTrainType...`), or 0 if the train has no driver.
It has nothing to do with the `ConsistType` of a consist blueprint (`eConsistType...`).

- Rail vehicles and engines: their own train.
- Signals and level crossings: the train being handled, so during `OnConsistPass` and `OnConsistApproach`; 0 at any other time.

The "UK TPWS OSS" grids read it, to let faster passenger trains by at a higher speed than freight.

## Timing
Immediate.

## Edge cases
A loose vehicle or a standing train without a driver gives 0.

## Evidence
Confidence: doc for the numbers, static analysis (2026-12-27) for where they come from
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/engine-function-reference
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/signalling-function-reference

Name: registered in GameManagerVC64.dll. Trace: offered by Engine (adds to rail vehicle); Level crossing; Rail vehicle (all); Signal (S02 captures); no call traced.

## IDA references
- `cRailVehicle::Lua_GetConsistType` 0x180c13120; `cDriver::GetServiceClass` 0x1808C15E0; `cConsist::GetDriver` 0x180C18380

## Open questions
- None.

# GetFuelLevel

Status: draft
Script types: engine (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Engine (adds to rail vehicle) (`cEngine`; access: `Call("GetFuelLevel")`; IDB `cEngine::Lua_GetFuelLevel`)

## Signature
`GetFuelLevel() -> level, capacity`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | number | tank units | fuel now |
| 2 | number | tank units | fuel tank capacity |

## Behaviour
Reads tank number 4 (fuel) of the engine simulation.

## Timing
Immediate.

## Edge cases
Returns nothing without an engine simulation. A missing tank gives 0, 0.

## Evidence
Confidence: static analysis (2026-12-21)

Name: registered in GameManagerVC64.dll. Trace: offered by Engine (adds to rail vehicle) (S02 captures); no call traced.

## IDA references
- `cEngine::Lua_GetFuelLevel` 0x180bcbcf0
- `cEngineSim::GetTank` 0x180bee9e0

## Open questions
- The unit of each tank (mass or volume).

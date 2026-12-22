# GetTenderWaterCurrent

Status: draft
Script types: engine (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Engine (adds to rail vehicle) (`cEngine`; access: `Call("GetTenderWaterCurrent")`; IDB `cEngine::Lua_GetTenderWaterCurrent`)

## Signature
`GetTenderWaterCurrent() -> level`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | number | tank units | water now |

## Behaviour
Tank number 5 (water) of a steam engine simulation. Returns nothing for a non-steam engine.

## Timing
Immediate.

## Edge cases
None found.

## Evidence
Confidence: static analysis (2026-12-21)

Name: registered in GameManagerVC64.dll. Trace: offered by Engine (adds to rail vehicle) (S02 captures); no call traced.

## IDA references
- `cEngine::Lua_GetTenderWaterCurrent` 0x180bcc050
- `cEngineSimSteam::GetWaterLevel` 0x180bedf40

## Open questions
- None.

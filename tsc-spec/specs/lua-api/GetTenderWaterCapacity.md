# GetTenderWaterCapacity

Status: draft
Script types: engine (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Engine (adds to rail vehicle) (`cEngine`; access: `Call("GetTenderWaterCapacity")`; IDB `cEngine::Lua_GetTenderWaterCapacity`)

## Signature
`GetTenderWaterCapacity() -> capacity`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | number | tank units | water tank capacity |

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
- `cEngine::Lua_GetTenderWaterCapacity` 0x180bcc1f0
- `cEngineSimSteam::GetWaterCapacity` 0x180bee490

## Open questions
- None.

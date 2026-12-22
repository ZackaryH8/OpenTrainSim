# AddTenderWater

Status: draft
Script types: engine (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Engine (adds to rail vehicle) (`cEngine`; access: `Call("AddTenderWater")`; IDB `cEngine::Lua_AddTenderWater`)

## Signature
`AddTenderWater(amount) -> added`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| amount | number | tank units; 1.0 if omitted |

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | number | tank units | the amount added, or 0 if the tank was already full |

## Behaviour
Tank number 5 (water) of a steam engine simulation. Returns nothing for a non-steam engine. Adds `amount` to it. The return value is `amount` even when only part of it fits.

## Timing
Immediate.

## Edge cases
None found.

## Evidence
Confidence: static analysis (2026-12-21)

Name: registered in GameManagerVC64.dll. Trace: offered by Engine (adds to rail vehicle) (S02 captures); no call traced.

## IDA references
- `cEngine::Lua_AddTenderWater` 0x180bcbe80
- `cEngineSimSteam::AddToTank` 0x180bed870

## Open questions
- None.

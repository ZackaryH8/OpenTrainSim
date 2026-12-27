# CheckOverspeed

Status: draft
Script types: engine sim
Direction: called by script
Subsystem: [scenarios](../scenarios.md), "Operational errors"

## Registered by
- Engine simulation (`cEngineSimComponent`; access: `Call("CheckOverspeed")`; IDB `cEngineSimComponent::Lua_CheckOverspeed`)

## Signature
`CheckOverspeed() -> nothing`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|

| Return | Type | Units | Meaning |
|---|---|---|---|

## Behaviour
Puts the emergency brake on if the engine is too fast: sets `EmergencyBrake` to 1 if it is under 0.1, counted against the
safety systems and not the driver. Too fast is

- faster than the track's limit where the engine is, or than 100 m/s where there is none; the speed is signed, so only going
  forwards counts; or
- faster than the blueprint's `MaxPermissibleSpeed`, if the player has "exceed permissible speed" braking on (option 14).

TPWS does not use this: its grids check the speed in their own script ([signalling](../signalling.md), message 12).

## Timing
Immediate.

## Edge cases
None found.

## Evidence
Confidence: static analysis (2026-12-27)

Name: registered in GameManagerVC64.dll. No trace yet. The only installed script that mentions it is the Black 5's `M6StopGoComponent.lua`.

## IDA references
- `cEngineSimComponent::Lua_CheckOverspeed` 0x180bd21c0, `cEngine::CheckOverspeed` 0x180bc9960, `cEngine::GetMaxSpeed` 0x180bc8680

## Open questions
- None.

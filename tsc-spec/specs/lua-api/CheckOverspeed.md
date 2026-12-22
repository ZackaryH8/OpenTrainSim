# CheckOverspeed

Status: draft
Script types: engine sim (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Engine simulation (`cEngineSimComponent`; access: `Call("CheckOverspeed")`; IDB `cEngineSimComponent::Lua_CheckOverspeed`)

## Signature
`CheckOverspeed(...) -> nothing`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|

| Return | Type | Units | Meaning |
|---|---|---|---|

## Behaviour
Calls one method (virtual +104) on the owning rail vehicle and discards its result. It reads no arguments and returns nothing.

## Timing
Immediate.

## Edge cases
None found.

## Evidence
Confidence: static analysis (2026-12-21)

Name: registered in GameManagerVC64.dll. No trace yet.

## IDA references
- `cEngineSimComponent::Lua_CheckOverspeed` 0x180bd21c0

## Open questions
- What the vehicle method does; no visible effect on scripts.

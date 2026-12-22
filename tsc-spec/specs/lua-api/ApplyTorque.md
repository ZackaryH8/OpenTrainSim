# ApplyTorque

Status: draft
Script types: engine sim (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Engine simulation (`cEngineSimComponent`; access: `Call("ApplyTorque")`; IDB `cEngineSimComponent::Lua_ApplyTorque`)

## Signature
`ApplyTorque(...) -> nothing`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|

| Return | Type | Units | Meaning |
|---|---|---|---|

## Behaviour
Does nothing: the function returns at once without reading its arguments.

## Timing
Immediate.

## Edge cases
None found.

## Evidence
Confidence: static analysis (2026-12-21)

Name: registered in GameManagerVC64.dll. No trace yet.

## IDA references
- `cEngineSimComponent::Lua_ApplyTorque` 0x180bd1f70

## Open questions
- None.

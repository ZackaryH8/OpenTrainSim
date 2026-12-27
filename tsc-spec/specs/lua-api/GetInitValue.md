# GetInitValue

Status: draft
Script types: engine sim (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Engine simulation sub-component (`cEngineSimSubComponent`; access: `Call("GetInitValue")`; IDB `cEngineSimSubComponent::Lua_GetInitValue`)

## Signature
`GetInitValue(name) -> value`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| name | string | initial value name, case-sensitive |

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | number | - | the value |

## Behaviour
Reads a named initial value from the sub-component's blueprint. Same list as `Get("InitValue", name)`.

**It can never be called**: no code in the game makes sub-components, so none of their scripts run.

## Timing
Immediate.

## Edge cases
Unknown name: returns nothing.

## Evidence
Confidence: static analysis (2026-12-21)

Name: registered in GameManagerVC64.dll. No trace yet.

## IDA references
- `cEngineSimSubComponent::Lua_GetInitValue` 0x180bd43b0

## Open questions
- None.

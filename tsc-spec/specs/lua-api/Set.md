# Set

Status: draft
Script types: engine sim (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Engine simulation sub-component (`cEngineSimSubComponent`; access: `Call("Set")`; IDB `cEngineSimSubComponent::Lua_Set`)

## Signature
`Set(component, name, value) -> nothing`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| component | string |  |
| name | string |  |
| value | number |  |

| Return | Type | Units | Meaning |
|---|---|---|---|

## Behaviour
Does nothing. It reads the three arguments and, unless `component` is `EngineIO`, builds the string `Set<name>`, then discards it without calling anything.

**It can never be called**: no code in the game makes sub-components, so none of their scripts run.

## Timing
Immediate.

## Edge cases
None found.

## Evidence
Confidence: static analysis (2026-12-21)

Name: registered in GameManagerVC64.dll. No trace yet.

## IDA references
- `cEngineSimSubComponent::Lua_Set` 0x180bd37a0

## Open questions
- None.

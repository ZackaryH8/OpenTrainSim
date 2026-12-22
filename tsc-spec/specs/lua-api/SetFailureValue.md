# SetFailureValue

Status: draft
Script types: engine sim (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Engine simulation (`cEngineSimComponent`; access: `Call("SetFailureValue")`; IDB `cEngineSimComponent::Lua_SetFailureValue`)

## Signature
`SetFailureValue(component, name, value) -> nothing`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| component | string | sub-component name, case-sensitive |
| name | string | which failure; its meaning is up to the sub-component |
| value | number | failure value |

| Return | Type | Units | Meaning |
|---|---|---|---|

## Behaviour
Passes `name` and `value` to every sub-component whose name equals `component`.

## Timing
Immediate.

## Edge cases
No match: nothing happens.

## Evidence
Confidence: static analysis (2026-12-21)

Name: registered in GameManagerVC64.dll. No trace yet.

## IDA references
- `cEngineSimComponent::Lua_SetFailureValue` 0x180bd1fc0

## Open questions
- Which names each sub-component type accepts (its virtual +72).

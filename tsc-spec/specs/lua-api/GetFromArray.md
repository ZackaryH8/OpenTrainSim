# GetFromArray

Status: draft
Script types: engine sim (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Engine simulation sub-component (`cEngineSimSubComponent`; access: `Call("GetFromArray")`; IDB `cEngineSimSubComponent::Lua_GetFromArray`)

## Signature
`GetFromArray(table, column, x) -> y`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| table | string | `xFromy` for the reverse lookup; anything else looks up y from x |
| column | string | name of the curve in the sub-component blueprint |
| x | number | input |

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | number | - | interpolated value, 0 if there is no curve of that name |

## Behaviour
Looks up `x` in the named curve of the sub-component blueprint. With `table` = `xFromy` the curve is read backwards (x from y). The names are case-sensitive.

**It can never be called**: no code in the game makes sub-components, so none of their scripts run.

## Timing
Immediate.

## Edge cases
None found.

## Evidence
Confidence: static analysis (2026-12-21)

Name: registered in GameManagerVC64.dll. No trace yet.

## IDA references
- `cEngineSimSubComponent::Lua_GetFromArray` 0x180bd3f70

## Open questions
- None.

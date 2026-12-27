# SubComponentUpdate

Status: draft
Script types: engine sim (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Engine simulation (`cEngineSimComponent`; access: `Call("SubComponentUpdate")`; IDB `cEngineSimComponent::Lua_SubComponentUpdate`)

## Signature
`SubComponentUpdate(component, value) -> nothing`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| component | string | sub-component name |
| value | number | passed on unchanged |

| Return | Type | Units | Meaning |
|---|---|---|---|

## Behaviour
Calls `SubComponentUpdate(value)` in the named sub-component's script, expecting no results.

**It has no effect**: no code in the game makes sub-components, so no name is ever known.

## Timing
Immediate.

## Edge cases
An unknown component name hits an assertion.

## Evidence
Confidence: static analysis (2026-12-21)

Name: registered in GameManagerVC64.dll. No trace yet.

## IDA references
- `cEngineSimComponent::Lua_SubComponentUpdate` 0x180bd1880

## Open questions
- None.

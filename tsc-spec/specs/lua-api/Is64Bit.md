# Is64Bit

Status: draft
Script types: all (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Global (every script) (`Global`; access: `global`; IDB `cScriptState::Lua_Is64Bit`)

## Signature
`Is64Bit() -> boolean`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | boolean | - | always true in the 64-bit game |

## Behaviour
Returns true.

## Timing
Immediate.

## Edge cases
None found.

## Evidence
Confidence: static analysis (2026-12-21)

Name: registered in GameManagerVC64.dll. No trace yet.

## IDA references
- `cScriptState::Lua_Is64Bit` 0x180d0eb30

## Open questions
- None.

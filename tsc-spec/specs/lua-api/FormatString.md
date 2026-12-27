# FormatString

Status: draft
Script types: scenario (traced); other scripts can reach it through `SysCall` too
Direction: called by script
Subsystem: (tbd)

## Registered by
- ScenarioManager (`cScenarioManager`; access: `SysCall("ScenarioManager:FormatString")`; IDB `cScenarioManager::Lua_FormatString`)

## Signature
`FormatString(format, ...) -> string`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| format | string | text or localisation key |
| ... | string | values for the placeholders |

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | string | - | the formatted text |

## Behaviour
`{0}`, `{1}` … are replaced by the extra arguments, counted from 0. Text after a colon in a placeholder is ignored (`{0:x}` is `{0}`). `{{` and `}}` give one brace. `format` and every extra argument are first localised: a string that is a UUID is replaced by its text in the current language, anything else stays as it is.

## Timing
Immediate.

## Edge cases
A placeholder with no matching argument produces nothing. One that does not start with a number counts as `{0}`. A single `}` stays; after a `{` that is never closed the rest is dropped.

## Evidence
Confidence: static analysis (2026-12-21)

Name: registered in GameManagerVC64.dll. Trace: offered by ScenarioManager (S02 captures); no call traced.

## IDA references
- `cScenarioManager::Lua_FormatString` 0x180ca4210
- `cScenarioManager::LocaliseString` 0x180cb0050

## Open questions
- None.

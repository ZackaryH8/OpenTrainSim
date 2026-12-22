# StopHighlightControl

Status: draft
Script types: scenario (traced); other scripts can reach it through `SysCall` too
Direction: called by script
Subsystem: (tbd)

## Registered by
- WindowsManager (`cWindowsManager`; access: `SysCall("WindowsManager:StopHighlightControl")`; IDB `cWindowsManager::Lua_StopHighlightControl`)

## Signature
`StopHighlightControl(name) -> 0|1`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| name | string | control name, case-sensitive |

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | number | - | 1 if a highlight was removed |

## Behaviour
Removes the named control from the list of highlighted controls.

## Timing
Immediate.

## Edge cases
None found.

## Evidence
Confidence: static analysis (2026-12-21)

Name: registered in GameManagerVC64.dll. Trace: offered by WindowsManager (S02 captures); no call traced.

## IDA references
- `cWindowsManager::Lua_StopHighlightControl` 0x180d88d80

## Open questions
- None.

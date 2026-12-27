# HighlightControl

Status: draft
Script types: scenario (traced); other scripts can reach it through `SysCall` too
Direction: called by script
Subsystem: (tbd)

## Registered by
- WindowsManager (`cWindowsManager`; access: `SysCall("WindowsManager:HighlightControl")`; IDB `cWindowsManager::Lua_HighlightControl`)

## Signature
`HighlightControl(controlName, duration, style) -> none documented`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| controlName | string | control |
| duration | number | s |
| style | number | not defined, use 0 |

| Return | Type | Units | Meaning |
|---|---|---|---|

## Behaviour
Draws attention to the control on the HUD for `duration`. Controls that are not on the HUD cannot be highlighted.

## Timing
Immediate.

## Edge cases
None found.

## Evidence
Confidence: doc
- http://ts1sdk.dovetailgames.com/reference-manual/ts-new-features/train-simulator-2014

Name: registered in GameManagerVC64.dll. Trace: offered by WindowsManager (S02 captures); no call traced.

## Open questions
- None.

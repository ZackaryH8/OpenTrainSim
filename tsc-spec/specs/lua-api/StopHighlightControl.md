# StopHighlightControl

Status: stub
Script types: scenario (traced); other scripts can reach it through `SysCall` too
Direction: called by script
Subsystem: (tbd)

## Registered by
- WindowsManager (`cWindowsManager`; access: `SysCall("WindowsManager:StopHighlightControl")`; IDB `cWindowsManager::Lua_StopHighlightControl`)

## Signature
`StopHighlightControl(?) -> ?`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|

| Return | Type | Units | Meaning |
|---|---|---|---|

## Behaviour
(tbd)

## Timing
(tbd)

## Edge cases
(tbd)

## Evidence
No public documentation found.

Name: registered in GameManagerVC64.dll. Trace: offered by WindowsManager (S02 captures); no call traced.

## Open questions
- Args and returns.

# FormatString

Status: stub
Script types: scenario (traced); other scripts can reach it through `SysCall` too
Direction: called by script
Subsystem: (tbd)

## Registered by
- ScenarioManager (`cScenarioManager`; access: `SysCall("ScenarioManager:FormatString")`; IDB `cScenarioManager::Lua_FormatString`)

## Signature
`FormatString(?) -> ?`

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

Name: registered in GameManagerVC64.dll. Trace: offered by ScenarioManager (S02 captures); no call traced.

## Open questions
- Args and returns.

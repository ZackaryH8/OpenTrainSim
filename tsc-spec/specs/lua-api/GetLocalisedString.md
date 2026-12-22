# GetLocalisedString

Status: draft
Script types: scenario (traced); other scripts can reach it through `SysCall` too
Direction: called by script
Subsystem: (tbd)

## Registered by
- ScenarioManager (`cScenarioManager`; access: `SysCall("ScenarioManager:GetLocalisedString")`; IDB `cScenarioManager::Lua_GetLocalisedString`)

## Signature
`GetLocalisedString(key) -> string`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| key | string | localisation UUID |

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | string | UTF-8 | text in the current language |

## Behaviour
Looks the UUID up in the scenario's string table, then in the game's. A string that is not a UUID is returned unchanged.

## Timing
Immediate.

## Edge cases
None found.

## Evidence
Confidence: static analysis (2026-12-21)

Name: registered in GameManagerVC64.dll. Trace: offered by ScenarioManager (S02 captures); no call traced.

## IDA references
- `cScenarioManager::Lua_GetLocalisedString` 0x180ca4570
- `cScenarioManager::LocaliseString` 0x180cb0050

## Open questions
- None.

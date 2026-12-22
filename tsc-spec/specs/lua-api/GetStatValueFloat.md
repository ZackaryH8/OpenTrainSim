# GetStatValueFloat

Status: draft
Script types: scenario (traced); other scripts can reach it through `SysCall` too
Direction: called by script
Subsystem: (tbd)

## Registered by
- AchievementManager (`cAchievementManager`; access: `SysCall("AchievementManager:GetStatValueFloat")`; IDB `cAchievementManager::Lua_GetStatValueFloat`)

## Signature
`GetStatValueFloat(name) -> value`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| name | string | Steam statistic name |

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | number | - | number value, 0 if unknown |

## Behaviour
Reads the Steam statistic `name`. A name that Steam rejects is remembered and not asked for again.

## Timing
Immediate.

## Edge cases
An unknown name hits an assertion and returns 0.

## Evidence
Confidence: static analysis (2026-12-21)

Name: registered in GameManagerVC64.dll. Trace: offered by AchievementManager (S02 captures); no call traced.

## IDA references
- `cAchievementManager::Lua_GetStatValueFloat` 0x1805cee00

## Open questions
- None.

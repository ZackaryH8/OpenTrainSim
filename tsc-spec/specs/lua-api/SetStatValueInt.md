# SetStatValueInt

Status: draft
Script types: scenario (traced); other scripts can reach it through `SysCall` too
Direction: called by script
Subsystem: (tbd)

## Registered by
- AchievementManager (`cAchievementManager`; access: `SysCall("AchievementManager:SetStatValueInt")`; IDB `cAchievementManager::Lua_SetStatValueInt`)

## Signature
`SetStatValueInt(value, name) -> nothing`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| value | number | integer value |
| name | string | Steam statistic name |

| Return | Type | Units | Meaning |
|---|---|---|---|

## Behaviour
Writes the Steam statistic `name`, only when the current scenario qualifies (a flag on its database record) and the value differs from the stored one.

## Timing
Immediate.

## Edge cases
None found.

## Evidence
Confidence: static analysis (2026-12-21)

Name: registered in GameManagerVC64.dll. Trace: offered by AchievementManager (S02 captures); no call traced.

## IDA references
- `cAchievementManager::Lua_SetStatValueInt` 0x1805cea20

## Open questions
- The argument order (value before name) is read from the code and not confirmed by a call.

# IsAtDestination

Status: draft
Script types: scenario (traced); other scripts can reach it through `SysCall` too
Direction: called by script
Subsystem: (tbd)

## Registered by
- ScenarioManager (`cScenarioManager`; access: `SysCall("ScenarioManager:IsAtDestination")`; IDB `cScenarioManager::Lua_IsAtDestination`)

## Signature
`IsAtDestination(service, destination) -> 0|1`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| service | string | service name |
| destination | string | destination name |

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | number | - | 1 if the service is at the destination, else 0 |

## Behaviour
Finds the train whose driver has the service name `service`, and says whether a marker called `destination` lies under any part of it.

## Timing
Immediate.

## Edge cases
Empty or missing names, or an unknown service, give 0.

## Evidence
Confidence: static analysis (2026-12-21)

Name: registered in GameManagerVC64.dll. Trace: offered by ScenarioManager (S02 captures); no call traced.

## IDA references
- `cScenarioManager::Lua_IsAtDestination` 0x180ca3f70

## Open questions
- None.

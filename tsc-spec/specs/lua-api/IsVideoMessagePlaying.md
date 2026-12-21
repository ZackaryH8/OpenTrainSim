# IsVideoMessagePlaying

Status: draft
Script types: scenario (traced); other scripts can reach it through `SysCall` too
Direction: called by script
Subsystem: (tbd)

## Registered by
- ScenarioManager (`cScenarioManager`; access: `SysCall("ScenarioManager:IsVideoMessagePlaying")`; IDB `cScenarioManager::Lua_IsVideoMessagePlaying`)

## Signature
`IsVideoMessagePlaying(videoAddress) -> boolean`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| videoAddress | string | video file |

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | boolean | - | true if playing |

## Behaviour
(tbd)

## Timing
(tbd)

## Edge cases
(tbd)

## Evidence
Confidence: doc
- http://ts1sdk.dovetailgames.com/reference-manual/ts-new-features/train-simulator-2014

Name: registered in GameManagerVC64.dll. Trace: offered by ScenarioManager (S02 captures); no call traced.

## Open questions
- Arguments and returns are not traced, only that the name is offered.

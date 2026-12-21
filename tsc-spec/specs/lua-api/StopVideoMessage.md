# StopVideoMessage

Status: draft
Script types: scenario (traced); other scripts can reach it through `SysCall` too
Direction: called by script
Subsystem: (tbd)

## Registered by
- ScenarioManager (`cScenarioManager`; access: `SysCall("ScenarioManager:StopVideoMessage")`; IDB `cScenarioManager::Lua_StopVideoMessage`)

## Signature
`StopVideoMessage(videoAddress) -> none documented`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| videoAddress | string | video file |

| Return | Type | Units | Meaning |
|---|---|---|---|

## Behaviour
Resumes the game if PlayVideoMessage paused it.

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

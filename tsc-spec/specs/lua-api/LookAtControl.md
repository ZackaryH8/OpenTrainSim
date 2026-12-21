# LookAtControl

Status: draft
Script types: scenario (traced); other scripts can reach it through `SysCall` too
Direction: called by script
Subsystem: (tbd)

## Registered by
- ScenarioManager (`cScenarioManager`; access: `SysCall("ScenarioManager:LookAtControl")`; IDB `cScenarioManager::Lua_LookAtControl`)

## Signature
`LookAtControl(controlName, lerpTime, duration, dstFov) -> none documented`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| controlName | string | control |
| lerpTime | number | s to reach the control |
| duration | number | how long to stay (s assumed) |
| dstFov | number | degrees, target field of view |

| Return | Type | Units | Meaning |
|---|---|---|---|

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

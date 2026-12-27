# StopDialogueSound

Status: draft
Script types: scenario (traced); other scripts can reach it through `SysCall` too
Direction: called by script
Subsystem: (tbd)

## Registered by
- ScenarioManager (`cScenarioManager`; access: `SysCall("ScenarioManager:StopDialogueSound")`; IDB `cScenarioManager::Lua_StopDialogueSound`)

## Signature
`StopDialogueSound(filename) -> none documented`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| filename | string | sound file |

| Return | Type | Units | Meaning |
|---|---|---|---|

## Behaviour
Stops every sound playing with that name, compared without case.

## Timing
Immediate.

## Edge cases
None playing: nothing happens.

## Evidence
Confidence: doc
- http://ts1sdk.dovetailgames.com/reference-manual/ts-new-features/train-simulator-2014

Name: registered in GameManagerVC64.dll. Trace: offered by ScenarioManager (S02 captures); no call traced.

## Open questions
- None.

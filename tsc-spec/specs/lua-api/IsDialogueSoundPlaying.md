# IsDialogueSoundPlaying

Status: draft
Script types: scenario (traced); other scripts can reach it through `SysCall` too
Direction: called by script
Subsystem: (tbd)

## Registered by
- ScenarioManager (`cScenarioManager`; access: `SysCall("ScenarioManager:IsDialogueSoundPlaying")`; IDB `cScenarioManager::Lua_IsDialogueSoundPlaying`)

## Signature
`IsDialogueSoundPlaying(filename) -> boolean`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| filename | string | sound file |

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | number | - | 1 if playing, else 0 |

## Behaviour
Whether a sound with that name is still playing, compared without case.

## Timing
Immediate.

## Edge cases
None found.

## Evidence
Confidence: doc
- http://ts1sdk.dovetailgames.com/reference-manual/ts-new-features/train-simulator-2014

Name: registered in GameManagerVC64.dll. Trace: offered by ScenarioManager (S02 captures); no call traced.

## Open questions
- None.

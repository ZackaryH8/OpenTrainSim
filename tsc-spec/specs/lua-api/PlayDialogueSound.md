# PlayDialogueSound

Status: draft
Script types: scenario (traced); other scripts can reach it through `SysCall` too
Direction: called by script
Subsystem: (tbd)

## Registered by
- ScenarioManager (`cScenarioManager`; access: `SysCall("ScenarioManager:PlayDialogueSound")`; IDB `cScenarioManager::Lua_PlayDialogueSound`)

## Signature
`PlayDialogueSound(filename) -> none documented`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| filename | string | .wav or .dav file |

| Return | Type | Units | Meaning |
|---|---|---|---|

## Behaviour
Plays the file of the scenario's folder for the player's language, or of `en/` if it is not there. Several sounds can play at
once.

## Timing
Immediate.

## Edge cases
A file that does not exist: nothing plays.

## Evidence
Confidence: doc
- http://ts1sdk.dovetailgames.com/reference-manual/ts-new-features/train-simulator-2014

Name: registered in GameManagerVC64.dll. Trace: offered by ScenarioManager (S02 captures); no call traced.

## Open questions
- None.

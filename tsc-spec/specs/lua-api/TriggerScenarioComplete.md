# TriggerScenarioComplete

Status: draft
Script types: scenario (traced); other scripts can reach it through `SysCall` too
Direction: called by script
Subsystem: (tbd)

## Registered by
- ScenarioManager (`cScenarioManager`; access: `SysCall("ScenarioManager:TriggerScenarioComplete")`; IDB `cScenarioManager::Lua_TriggerScenarioComplete`)

## Signature
`TriggerScenarioComplete(message) -> none documented`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| message | string | text shown |

| Return | Type | Units | Meaning |
|---|---|---|---|

## Behaviour
Ends the scenario as a success, whatever became of the instructions, and shows the text.

## Timing
At once.

## Edge cases
None found.

## Evidence
Confidence: doc
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/scenario-function-reference

Name: registered in GameManagerVC64.dll. Trace: offered by ScenarioManager (S02 captures); no call traced.

## Open questions
- None.

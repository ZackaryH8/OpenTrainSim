# ShowAlertMessageExt

Status: draft
Script types: scenario (traced); other scripts can reach it through `SysCall` too
Direction: called by script
Subsystem: (tbd)

## Registered by
- ScenarioManager (`cScenarioManager`; access: `SysCall("ScenarioManager:ShowAlertMessageExt")`; IDB `cScenarioManager::Lua_ShowAlertMessageExt`)

## Signature
`ShowAlertMessageExt(title, message, time, event) -> none documented`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| title | string | title |
| message | string | text |
| time | number | s, 0 = indefinite |
| event | string | event fired when the message is clicked |

| Return | Type | Units | Meaning |
|---|---|---|---|

## Behaviour
If title or message is a UUID it is used as a key into the language table.

## Timing
(tbd)

## Edge cases
(tbd)

## Evidence
Confidence: doc
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/scenario-function-reference

Name: registered in GameManagerVC64.dll. Trace: offered by ScenarioManager (S02 captures); no call traced.

## Open questions
- Arguments and returns are not traced, only that the name is offered.

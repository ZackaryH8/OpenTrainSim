# ShowMessage

Status: draft
Script types: scenario (traced); other scripts can reach it through `SysCall` too
Direction: called by script
Subsystem: (tbd)

## Registered by
- ScenarioManager (`cScenarioManager`; access: `SysCall("ScenarioManager:ShowMessage")`; IDB `cScenarioManager::Lua_ShowMessage`)

## Signature
`ShowMessage(title, message, type) -> none documented`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| title | string | title |
| message | string | text |
| type | number | 0 = info, 1 = alert |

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

## Time on screen (static)
`ShowMessage` gives no time, so the box keeps the 20 s it is made with (`cMessage::ctor`), plus 0.75 s coming and
going (see `ShowAlertMessageExt.md`); this holds for alerts too. An info message pauses the game instead if the
player has turned on the Gameplay "Pause Messages" option (`GameplayPauseMessages`, off by default).
`cScenarioManager::Lua_ShowMessage` 0x180ca11c0, `cMessageManager::vf8` 0x180f27b20.

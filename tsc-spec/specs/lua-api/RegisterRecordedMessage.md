# RegisterRecordedMessage

Status: draft
Script types: scenario (traced); other scripts can reach it through `SysCall` too
Direction: called by script
Subsystem: (tbd)

## Registered by
- ScenarioManager (`cScenarioManager`; access: `SysCall("ScenarioManager:RegisterRecordedMessage")`; IDB `cScenarioManager::Lua_RegisterRecordedMessage`)

## Signature
`RegisterRecordedMessage(playCallback, stopCallback, playInstantly) -> none documented`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| playCallback | string | script function run when the user opens the message |
| stopCallback | string | script function run when the user leaves it |
| playInstantly | number | 0 or 1, play now instead of only saving it |

| Return | Type | Units | Meaning |
|---|---|---|---|

## Behaviour
Adds a message to the list of recorded ones, which the player can open again at any time. Opening it calls the script's
function `playCallback`; leaving it calls `stopCallback`.

## Timing
With `playInstantly` it is opened at once.

## Edge cases
A saved game keeps the list.

## Evidence
Confidence: doc
- http://ts1sdk.dovetailgames.com/reference-manual/ts-new-features/train-simulator-2014

Name: registered in GameManagerVC64.dll. Trace: offered by ScenarioManager (S02 captures); no call traced.

## Open questions
- None.

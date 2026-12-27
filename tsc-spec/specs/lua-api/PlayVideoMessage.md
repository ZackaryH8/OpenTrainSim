# PlayVideoMessage

Status: draft
Script types: scenario (traced); other scripts can reach it through `SysCall` too
Direction: called by script
Subsystem: (tbd)

## Registered by
- ScenarioManager (`cScenarioManager`; access: `SysCall("ScenarioManager:PlayVideoMessage")`; IDB `cScenarioManager::Lua_PlayVideoMessage`)

## Signature
`PlayVideoMessage(videoAddress, type, paused, controls, style) -> none documented`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| videoAddress | string | video file |
| type | number | 0 fullscreen, 1 front and centred, 2 video call |
| paused | number | pause the game while playing (1/0 in typings) |
| controls | number | sum of play 1, pause 2, stop 4, seek 8 |
| style | number | not defined, use 0 |

| Return | Type | Units | Meaning |
|---|---|---|---|

## Behaviour
The file is looked up as for `PlayDialogueSound`. `style` may be a text with `border_colour`. With `paused` the game waits
until the video is closed.

## Timing
Immediate.

## Edge cases
A file that does not exist: nothing is shown.

## Evidence
Confidence: doc
- http://ts1sdk.dovetailgames.com/reference-manual/ts-new-features/train-simulator-2014
- community TypeScript typings for the RailWorks API (local copy; origin URL not recorded)

Name: registered in GameManagerVC64.dll. Trace: offered by ScenarioManager (S02 captures); no call traced.

## Open questions
- None.

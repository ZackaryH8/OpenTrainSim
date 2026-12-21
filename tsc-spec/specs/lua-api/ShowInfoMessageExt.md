# ShowInfoMessageExt

Status: draft
Script types: scenario (traced); other scripts can reach it through `SysCall` too
Direction: called by script
Subsystem: (tbd)

## Registered by
- ScenarioManager (`cScenarioManager`; access: `SysCall("ScenarioManager:ShowInfoMessageExt")`; IDB `cScenarioManager::Lua_ShowInfoMessageExt`)

## Signature
`ShowInfoMessageExt(title, message, time, pos, size, pause) -> none documented`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| title | string | title |
| message | string | text |
| time | number | s, 0 = indefinite |
| pos | number | top 1, vcentre 2, bottom 4, left 8, centre 16, right 32 |
| size | number | 0 small, 1 regular, 2 large |
| pause | boolean | pause the game while shown |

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
- community TypeScript typings for the RailWorks API (local copy; origin URL not recorded)

Name: registered in GameManagerVC64.dll. Trace: offered by ScenarioManager (S02 captures).

## Open questions
- The typings pass pause as 1/0.

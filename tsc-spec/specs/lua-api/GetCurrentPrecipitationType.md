# GetCurrentPrecipitationType

Status: draft
Script types: scenario (traced); other scripts can reach it through `SysCall` too
Direction: called by script
Subsystem: (tbd)

## Registered by
- WeatherController (`cWeatherController`; access: `SysCall("WeatherController:GetCurrentPrecipitationType")`; IDB `cWeatherController::Lua_GetCurrentPrecipitationType`)

## Signature
`GetCurrentPrecipitationType() -> number`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | number | - | 0 rain, 1 sleet, 2 hail, 3 snow |

## Behaviour
(tbd)

## Timing
(tbd)

## Edge cases
(tbd)

## Evidence
Confidence: doc
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/scenario-function-reference

Name: registered in GameManagerVC64.dll. Trace: offered by WeatherController (S02 captures); no call traced.

## Open questions
- Arguments and returns are not traced, only that the name is offered.

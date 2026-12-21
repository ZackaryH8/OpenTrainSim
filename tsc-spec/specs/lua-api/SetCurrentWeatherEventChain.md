# SetCurrentWeatherEventChain

Status: draft
Script types: scenario (traced); other scripts can reach it through `SysCall` too
Direction: called by script
Subsystem: (tbd)

## Registered by
- WeatherController (`cWeatherController`; access: `SysCall("WeatherController:SetCurrentWeatherEventChain")`; IDB `cWeatherController::Lua_SetCurrentWeatherEventChain`)

## Signature
`SetCurrentWeatherEventChain(name) -> none documented`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| name | string | triggered weather event chain |

| Return | Type | Units | Meaning |
|---|---|---|---|

## Behaviour
Starts the chain; a blank or omitted name stops the current one.

## Timing
(tbd)

## Edge cases
(tbd)

## Evidence
Confidence: doc
- http://ts1sdk.dovetailgames.com/reference-manual/ts-new-features/train-simulator-2013

Name: registered in GameManagerVC64.dll. Trace: offered by WeatherController (S02 captures); no call traced.

## Open questions
- Arguments and returns are not traced, only that the name is offered.

# GetConsistSpeed

Status: draft
Script types: level crossing | signal (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Signal (`Network::cSignalComponent`; access: `Call("GetConsistSpeed")`; IDB `Network::cSignalComponent::Lua_GetConsistSpeed`)
- Level crossing (`Network::cLevelCrossingComponent`; access: `Call("GetConsistSpeed")`; IDB `Network::cLevelCrossingComponent::Lua_GetConsistSpeed`)

## Signature
`GetConsistSpeed() -> number`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | number | m/s | speed of the consist passing the link |

## Behaviour
(tbd)

## Timing
Documented as safe only while handling a consist pass.

## Edge cases
(tbd)

## Evidence
Confidence: doc
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/signalling-function-reference

Name: registered in GameManagerVC64.dll. Trace: offered by Level crossing; Signal (S02 captures); no call traced.

## Open questions
- Arguments and returns are not traced, only that the name is offered.

# SetParameter

Status: draft
Script types: engine/wagon (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Sound component (`cSoundComponent`; access: `Call("<child>:SetParameter")`; IDB `cSoundComponent::Lua_SetParameter`)

## Signature
`SetParameter(name, value) -> none documented`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| name | string | audio parameter name |
| value | number | value |

| Return | Type | Units | Meaning |
|---|---|---|---|

## Behaviour
Sets a parameter on an audio proxy.

## Timing
(tbd)

## Edge cases
(tbd)

## Evidence
Confidence: doc
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/engine-function-reference

Name: registered in GameManagerVC64.dll. No trace yet.

## Open questions
- Confirm against a trace (S02).

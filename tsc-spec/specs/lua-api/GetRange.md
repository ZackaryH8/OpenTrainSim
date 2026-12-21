# GetRange

Status: draft
Script types: engine/scenery (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Point light child (`cPointLightComponent`; access: `Call("<child>:GetRange")`; IDB `cPointLightComponent::Lua_GetRange`)
- Spot light child (`cSpotLightComponent`; access: `Call("<child>:GetRange")`; IDB `cSpotLightComponent::Lua_GetRange`)

## Signature
`GetRange() -> number`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | number | m | light range |

## Behaviour
(tbd)

## Timing
(tbd)

## Edge cases
(tbd)

## Evidence
Confidence: doc
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/engine-function-reference

Name: registered in GameManagerVC64.dll. Trace: offered by Point light child; Spot light child (S02 captures); no call traced.

## Open questions
- Arguments and returns are not traced, only that the name is offered.

# SetPenumbraAngle

Status: draft
Script types: engine/scenery (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Spot light child (`cSpotLightComponent`; access: `Call("<child>:SetPenumbraAngle")`; IDB `cSpotLightComponent::Lua_SetPenumbraAngle`)

## Signature
`SetPenumbraAngle(penumbra) -> none documented`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| penumbra | number | degrees, inner cone |

| Return | Type | Units | Meaning |
|---|---|---|---|

## Behaviour
(tbd)

## Timing
(tbd)

## Edge cases
(tbd)

## Evidence
Confidence: doc
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/engine-function-reference

Name: registered in GameManagerVC64.dll. Trace: offered by Spot light child (S02 captures); no call traced.

## Open questions
- Arguments and returns are not traced, only that the name is offered.

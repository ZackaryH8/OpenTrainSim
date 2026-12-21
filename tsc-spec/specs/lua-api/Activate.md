# Activate

Status: draft
Script types: engine/scenery (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Point light child (`cPointLightComponent`; access: `Call("<child>:Activate")`; IDB `cPointLightComponent::Lua_Activate`)
- Spot light child (`cSpotLightComponent`; access: `Call("<child>:Activate")`; IDB `cSpotLightComponent::Lua_Activate`)

## Signature
`Activate(value) -> none documented`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| value | number | 1 = on, 0 = off |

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

Name: registered in GameManagerVC64.dll. Trace: offered by Point light child; Spot light child (S02 captures); no call traced.

## Open questions
- Arguments and returns are not traced, only that the name is offered.

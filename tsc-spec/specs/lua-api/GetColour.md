# GetColour

Status: draft
Script types: engine/scenery (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Point light child (`cPointLightComponent`; access: `Call("<child>:GetColour")`; IDB `cPointLightComponent::Lua_GetColour`)
- Spot light child (`cSpotLightComponent`; access: `Call("<child>:GetColour")`; IDB `cSpotLightComponent::Lua_GetColour`)

## Signature
`GetColour() -> number, number, number`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | number | - | r |
| 2 | number | - | g |
| 3 | number | - | b |

## Behaviour
Returns the light component's stored colour unscaled: the blueprint's (or the saved instance's, see
[lights.md](../lights.md)) until `SetColour` (IDA `cPointLightComponent::Lua_GetColour` 0x1809bd380, field +0x68).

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

# GetPenumbraAngle

Status: draft
Script types: engine/scenery (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Spot light child (`cSpotLightComponent`; access: `Call("<child>:GetPenumbraAngle")`; IDB `cSpotLightComponent::Lua_GetPenumbraAngle`)

## Signature
`GetPenumbraAngle() -> number`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | number | degrees | inner cone |

## Behaviour
*Static* (IDA, 0x1809c0800). Returns the spot light's angle in degrees: the blueprint's `Theta`
(lights.md) until `SetPenumbraAngle` is called.

## Timing
(tbd)

## Edge cases
(tbd)

## Evidence
Confidence: static
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/engine-function-reference

Name: registered in GameManagerVC64.dll. Trace: offered by Spot light child (S02 captures); no call traced.

## Open questions
- Not traced live. A light placed in a scenery tile may have saved angles of its own (lights.md).

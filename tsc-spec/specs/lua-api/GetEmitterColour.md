# GetEmitterColour

Status: draft
Script types: engine/scenery (inferred, unconfirmed)
Direction: called by script
Subsystem: particles

## Registered by
- Particle emitter child (`cEmitterComponent`; access: `Call("<child>:GetEmitterColour")`; IDB `cEmitterComponent::Lua_GetEmitterColour`)

## Signature
`GetEmitterColour() -> number, number, number, number`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | number | - | r |
| 2 | number | - | g |
| 3 | number | - | b |
| 4 | number | - | a |

## Behaviour
*Static* (IDA, `Lua_GetEmitterColour` 0x180b51480). Returns the emitter's tint, which
`SetEmitterColour` sets (alpha 1 if it is left out). It starts as 1, 1, 1, 1 (the emitter's
constructor) and is not read from the blueprint: the particle colours there (`_HcInitialColor`,
`_HcMidColor`, `_HcFinalColor`) are kept apart from it.

## Timing
The value at that moment.

## Edge cases
None.

## Evidence
Confidence: static
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/engine-function-reference

Name: registered in GameManagerVC64.dll. Trace: offered by Particle emitter child (S02 captures); no call traced.

## Open questions
None.

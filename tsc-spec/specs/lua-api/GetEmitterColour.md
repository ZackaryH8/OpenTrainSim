# GetEmitterColour

Status: draft
Script types: engine/scenery (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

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
(tbd)

## Timing
(tbd)

## Edge cases
(tbd)

## Evidence
Confidence: doc
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/engine-function-reference

Name: registered in GameManagerVC64.dll. Trace: offered by Particle emitter child (S02 captures); no call traced.

## Open questions
- Arguments and returns are not traced, only that the name is offered.

# SetInitialVelocityMultiplier

Status: draft
Script types: engine/scenery (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Particle emitter child (`cEmitterComponent`; access: `Call("<child>:SetInitialVelocityMultiplier")`; IDB `cEmitterComponent::Lua_SetInitialVelocityMultiplier`)

## Signature
`SetInitialVelocityMultiplier(value) -> none documented`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| value | number | multiplier on X, Y and Z velocity, default 1 |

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

Name: registered in GameManagerVC64.dll. Trace: offered by Particle emitter child (S02 captures); no call traced.

## Open questions
- Arguments and returns are not traced, only that the name is offered.

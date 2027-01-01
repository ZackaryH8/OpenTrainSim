# SetInitialVelocityMultiplier

Status: draft
Script types: engine/scenery (inferred, unconfirmed)
Direction: called by script
Subsystem: particles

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
*Static* (IDA, 0x180B51810). Multiplies the blueprint's `_vInitVelocity`, all three parts, for particles released from now on (../particles.md, rule 10).
It replaces the multiplier set before; it does not add up.

## Timing
At once; seen from the next update of the emitter.

## Edge cases
(tbd)

## Evidence
Confidence: static
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/engine-function-reference

Name: registered in GameManagerVC64.dll. Trace: offered by Particle emitter child (S02 captures); no call traced.

## Open questions
None.

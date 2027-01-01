# SetEmitterRate

Status: draft
Script types: engine/scenery (inferred, unconfirmed)
Direction: called by script
Subsystem: particles

## Registered by
- Particle emitter child (`cEmitterComponent`; access: `Call("<child>:SetEmitterRate")`; IDB `cEmitterComponent::Lua_SetEmitterRate`)

## Signature
`SetEmitterRate(rate) -> none documented`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| rate | number | seconds between releases: smaller gives more. 0 stops it. (The documentation says multiplier, default 1; the code does not multiply.) |

| Return | Type | Units | Meaning |
|---|---|---|---|

## Behaviour
*Static* (IDA). Replaces the blueprint's `_fEmissionRate` as it is. Use, and the burst after going from 0 to a higher rate: ../particles.md, rules 7 and 8.

## Timing
(tbd)

## Edge cases
(tbd)

## Evidence
Confidence: static
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/engine-function-reference

Name: registered in GameManagerVC64.dll. Trace: offered by Particle emitter child (S02 captures); no call traced.

## Open questions
- Arguments and returns are not traced, only that the name is offered.

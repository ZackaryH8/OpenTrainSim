# GetEmitterRate

Status: draft
Script types: engine/scenery (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Particle emitter child (`cEmitterComponent`; access: `Call("<child>:GetEmitterRate")`; IDB `cEmitterComponent::Lua_GetEmitterRate`)

## Signature
`GetEmitterRate() -> number`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | number | the blueprint's | emission rate |

## Behaviour
*Static* (IDA, `Lua_GetEmitterRate` 0x180b515a0). Returns the emitter's emission rate. It starts as
the blueprint's `_fEmissionRate` (`cEmitterComponentBlueprint`, `_sEmitterProperties`); a blueprint
value of exactly 0 becomes 0.0001 (0x180b56403). `SetEmitterRate` writes the same number as it is,
so after `SetEmitterRate(0)` the getter returns 0. The documentation calls it a multiplier with 1
as the default; the code holds the rate itself.

## Timing
(tbd)

## Edge cases
(tbd)

## Evidence
Confidence: static for the value returned
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/engine-function-reference

Name: registered in GameManagerVC64.dll. Trace: offered by Particle emitter child (S02 captures); no call traced.

## Open questions
- The docs' scenario example calls GetEmitRate, which is not a registered name.
- Whether a rate of 0 stops the particles altogether (the documentation says so) is not traced.

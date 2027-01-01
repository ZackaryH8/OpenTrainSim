# RestartEmitter

Status: draft
Script types: engine/scenery (inferred, unconfirmed)
Direction: called by script
Subsystem: particles

## Registered by
- Particle emitter child (`cEmitterComponent`; access: `Call("<child>:RestartEmitter")`; IDB `cEmitterComponent::Lua_RestartEmitter`)

## Signature
`RestartEmitter() -> none documented`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|

| Return | Type | Units | Meaning |
|---|---|---|---|

## Behaviour
*Static* (IDA, 0x180B51780). Puts the number to release back to `_iParticlesToRelease`, divided by quality, and wakes an emitter that was culled or had stopped. It changes neither the rate nor whether the emitter is switched on (../particles.md, rules 1 and 9).

## Timing
At once; seen from the next update of the emitter.

## Edge cases
After a roll-off without restart the rate is 0, so it gives nothing until `SetEmitterRate`. At quality 0 and 1 it gives fewer than the first run, which is not divided.

## Evidence
Confidence: static
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/engine-function-reference

Name: registered in GameManagerVC64.dll. Trace: offered by Particle emitter child (S02 captures); no call traced.

## Open questions
None.

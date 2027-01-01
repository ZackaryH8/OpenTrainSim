# SetEmitterColour

Status: draft
Script types: engine/scenery (inferred, unconfirmed)
Direction: called by script
Subsystem: particles

## Registered by
- Particle emitter child (`cEmitterComponent`; access: `Call("<child>:SetEmitterColour")`; IDB `cEmitterComponent::Lua_SetEmitterColour`)

## Signature
`SetEmitterColour(r, g, b, a) -> none documented`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| r | number | red multiplier |
| g | number | green multiplier |
| b | number | blue multiplier |
| a | number | optional alpha |

| Return | Type | Units | Meaning |
|---|---|---|---|

## Behaviour
*Static* (IDA, 0x180B51080). Sets the tint that particles released from now on are multiplied by (../particles.md, rules 10 and 15).
With three numbers alpha becomes 1.

## Timing
At once; seen from the next update of the emitter.

## Edge cases
With fewer than three numbers nothing changes.

## Evidence
Confidence: static
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/engine-function-reference

Name: registered in GameManagerVC64.dll. Trace: offered by Particle emitter child (S02 captures); no call traced.

## Open questions
None.

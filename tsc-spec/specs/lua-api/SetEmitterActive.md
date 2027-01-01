# SetEmitterActive

Status: draft
Script types: engine/scenery (inferred, unconfirmed)
Direction: called by script
Subsystem: particles

## Registered by
- Particle emitter child (`cEmitterComponent`; access: `Call("<child>:SetEmitterActive")`; IDB `cEmitterComponent::Lua_SetEmitterActive`)

## Signature
`SetEmitterActive(active) -> none documented`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| active | number | 1 = on, 0 = off |

| Return | Type | Units | Meaning |
|---|---|---|---|

## Behaviour
*Static* (IDA, 0x180B513D0). Any number but 0 switches the emitter on, 0 off. Particles already out live on. Off does not build up a backlog (../particles.md, rule 8).

## Timing
At once; seen from the next update of the emitter.

## Edge cases
The engine may switch it again (../particles.md, rules 18 and 20).

## Evidence
Confidence: static
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/engine-function-reference

Name: registered in GameManagerVC64.dll. Trace: offered by Particle emitter child (S02 captures); no call traced.

## Open questions
None.

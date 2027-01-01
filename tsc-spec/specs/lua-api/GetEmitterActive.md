# GetEmitterActive

Status: draft
Script types: engine/scenery (inferred, unconfirmed)
Direction: called by script
Subsystem: particles

## Registered by
- Particle emitter child (`cEmitterComponent`; access: `Call("<child>:GetEmitterActive")`; IDB `cEmitterComponent::Lua_GetEmitterActive`)

## Signature
`GetEmitterActive() -> number`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | number | - | 1 if active, 0 if not |

## Behaviour
*Static* (IDA, 0x180B51690). Whether the emitter releases particles: 1 until a script or its engine switches it off (../particles.md, rules 18 and 20). The end of its roll-off sets the rate to 0 and leaves this at 1 (rule 9).
A number, like all such results (../lua-runtime.md, "No boolean results"), so in Lua 0 counts as true in an `if`.

## Timing
The value at that moment.

## Edge cases
An emitter that `ActivateEntity` has switched off still gives its own value.

## Evidence
Confidence: static
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/engine-function-reference
- community TypeScript typings for the RailWorks API (local copy; origin URL not recorded)

Name: registered in GameManagerVC64.dll. Trace: offered by Particle emitter child (S02 captures); no call traced.

## Open questions
None.

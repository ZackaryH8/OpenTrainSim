# GetEmitterActive

Status: draft
Script types: engine/scenery (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Particle emitter child (`cEmitterComponent`; access: `Call("<child>:GetEmitterActive")`; IDB `cEmitterComponent::Lua_GetEmitterActive`)

## Signature
`GetEmitterActive() -> boolean`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | boolean | - | true if active |

## Behaviour
(tbd)

## Timing
(tbd)

## Edge cases
(tbd)

## Evidence
Confidence: doc
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/engine-function-reference
- community TypeScript typings for the RailWorks API (local copy; origin URL not recorded)

Name: registered in GameManagerVC64.dll. Trace: offered by Particle emitter child (S02 captures); no call traced.

## Open questions
- Docs say true, the typings compare with 1; confirm the returned Lua type.

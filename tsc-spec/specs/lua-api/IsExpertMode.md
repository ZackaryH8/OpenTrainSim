# IsExpertMode

Status: draft
Script types: scenery (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Scripted scenery object (`cScriptComponent`; access: `Call("IsExpertMode")`; IDB `cScriptComponent::Lua_IsExpertMode`)

## Signature
`IsExpertMode() -> number`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | number | - | 1 = expert controls, 0 = not |

## Behaviour
Available to every script, as `Call("IsExpertMode")`. Static analysis (`cScriptComponent::Lua_IsExpertMode`,
0x180d08770): the difficulty option equals 2. Pushed as the number 1 or 0 (same push as `GetIsPlayer`, whose capture
returns 1). Without it the Class 375's script behaves as in simple mode and resets `ThrottleAndBrake` from
`SimpleThrottle` every frame.

## Timing
(tbd)

## Edge cases
(tbd)

## Evidence
Confidence: doc
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/engine-function-reference

Name: registered in GameManagerVC64.dll. Trace: offered by Scripted scenery object (S02 captures); no call traced.

## Open questions
- Arguments and returns are not traced, only that the name is offered.

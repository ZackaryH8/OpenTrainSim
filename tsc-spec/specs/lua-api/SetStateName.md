# SetStateName

Status: draft
Script types: scenery (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Scripted scenery object (`cScriptComponent`; access: `Call("SetStateName")`; IDB `cScriptComponent::Lua_SetStateName`)

## Signature
`SetStateName(name) -> nothing`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| name | string | state name |

| Return | Type | Units | Meaning |
|---|---|---|---|

## Behaviour
Passes `name` to the owning object twice (virtual +248, then +264), which hands it to the object's state machinery (virtual +72 and +88 of the same sub-object).

## Timing
Immediate.

## Edge cases
None found.

## Evidence
Confidence: static analysis (2026-12-21)

Name: registered in GameManagerVC64.dll. Trace: offered by Scripted scenery object (S02 captures); no call traced.

## IDA references
- `cScriptComponent::Lua_SetStateName` 0x180d083a0

## Open questions
- What a state name changes on screen.

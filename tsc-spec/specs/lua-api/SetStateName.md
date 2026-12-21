# SetStateName

Status: draft
Script types: scenery (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Scripted scenery object (`cScriptComponent`; access: `Call("SetStateName")`; IDB `cScriptComponent::Lua_SetStateName`)

## Signature
`SetStateName(name)` -> nothing

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| 1 | string | The state's name. |

| Return | Type | Units | Meaning |
|---|---|---|---|

## Behaviour
Hands the string to the owning object twice (two virtual calls, +248 and +264 of the object the call was made on). Nothing comes back. Works from any script component, whatever it is attached to. The engine stores it per script and does nothing else.

## Timing
(tbd)

## Edge cases
(tbd)

## Evidence
No public documentation found.

Name: registered in GameManagerVC64.dll. Trace: offered by Scripted scenery object (S02 captures); no call traced.

## IDA references
- `cScriptComponent::Lua_SetStateName` 0x180d083a0

## Open questions
- What the owner does with it besides the debug text (the call goes through two virtual methods of the owning object); no installed script calls it, so there is no trace to compare.

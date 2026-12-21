# SetDebugDisplay

Status: draft
Script types: scenery (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Scripted scenery object (`cScriptComponent`; access: `Call("SetDebugDisplay")`; IDB `cScriptComponent::Lua_SetDebugDisplay`)

## Signature
`SetDebugDisplay(show)` -> nothing

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| 1 | bool (number) | Non-zero shows the owner's debug text. |

| Return | Type | Units | Meaning |
|---|---|---|---|

## Behaviour
Reads one flag (non-zero is true) and passes it to the owning object (virtual +232). Nothing comes back. The engine stores it per script and does nothing else.

## Timing
(tbd)

## Edge cases
(tbd)

## Evidence
No public documentation found.

Name: registered in GameManagerVC64.dll. Trace: offered by Scripted scenery object (S02 captures); no call traced.

## IDA references
- `cScriptComponent::Lua_SetDebugDisplay` 0x180d08150

## Open questions
- What the owner does with it besides the debug text (the call goes through two virtual methods of the owning object); no installed script calls it, so there is no trace to compare.

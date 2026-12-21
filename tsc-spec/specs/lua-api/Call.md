# Call

Status: draft
Script types: all (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Global (every script) (`Global`; access: `global`; IDB `cScriptState::Lua_Call`)

## Signature
`Call(target, ...) -> any`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| target | string | "Fn", "*:Fn" or "name:Fn" |
| ... | any | arguments of Fn |

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | any | - | return values of Fn |

## Behaviour
"Fn" searches the owning entity only. "*:Fn" searches it and all descendants, first match wins. "name:Fn" searches for the first descendant with that name that implements Fn.

Static analysis: with no colon, the entity's own functions are tried, then its components'. With a colon, the
search starts at the **topmost parent** of the calling script's entity, not at the entity itself; `*` matches
every name. So `Call("*:GetSimulationTime", 0)` reaches the script component's own function, and extra
arguments do not change which function is found.

## Timing
(tbd)

## Edge cases
(tbd)

## Evidence
Confidence: doc
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/engine-function-reference

Name: registered in GameManagerVC64.dll. No trace yet.

## IDA references
| Function | Address | What is there |
|---|---|---|
| `cScriptState::Lua_Call` | 0x180d0e440 | takes the target off the stack, calls the owning entity |
| `cEntity::CallFunction` | 0x1806f8c50 | splits at the colon, walks to the topmost parent, handles `*` |
| `cEntity::ScanEntities` | 0x1806faee0 | name match, then depth-first over children until one answers |
| `cEntity::CallOwnFunction` | 0x1806fb0d0 | the entity's function table, then each component's |

## Open questions
- Confirm against a trace (S02).

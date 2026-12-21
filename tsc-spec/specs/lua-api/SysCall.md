# SysCall

Status: draft
Script types: all (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Global (every script) (`Global`; access: `global`; IDB `cScriptState::Lua_SysCall`)

## Signature
`SysCall(target, ...) -> any`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| target | string | "Module:Fn", "Object:Fn" or "Object:Child:Fn" |
| ... | any | arguments of Fn |

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | any | - | return values of Fn |

## Behaviour
Used by scenario scripts. PlayerEngine always means the player's engine; named objects and rail vehicle numbers also work.

## Timing
(tbd)

## Edge cases
(tbd)

## Evidence
Confidence: doc
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/scenario-function-reference

Name: registered in GameManagerVC64.dll. No trace yet.

## Open questions
- Confirm against a trace (S02).

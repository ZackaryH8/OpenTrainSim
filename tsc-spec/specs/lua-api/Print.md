# Print

Status: stub
Script types: all (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Global (every script) (`Global`; access: `global`; IDB `cScriptState::Lua_Print`)

## Signature
`Print(text) -> none documented`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| text | string | text to print |

| Return | Type | Units | Meaning |
|---|---|---|---|

## Behaviour
Seen in the docs' examples only.

## Timing
(tbd)

## Edge cases
(tbd)

## Evidence
Confidence: usage
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/engine-function-reference

Name: registered in GameManagerVC64.dll. No trace yet.

## Open questions
- Where the output goes.

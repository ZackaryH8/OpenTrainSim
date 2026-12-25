# GetId

Status: draft
Script types: signal (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Signal (`Network::cSignalComponent`; access: `Call("GetId")`; IDB `Network::cSignalComponent::Lua_GetId`)

## Signature
`GetId() -> string`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | string | - | the signal's `Area` then `Number`, joined with nothing between |

## Behaviour
- Returns the component's `Area` string (`+136`) followed by its `Number` string (`+144`). It is not the GUID.
  Stock UK scripts print "NA" in their debug lines when it is empty, which it is on every signal of the Great Western
  route.

## Timing
(tbd)

## Edge cases
(tbd)

## Evidence
Confidence: static analysis
- IDA: `Network::cSignalComponent::Lua_GetId` 0x180AE8A00; field offsets confirmed by the reflection accessors (Area 0x180AA7680, Number 0x180AA77A0).
- community typings, citing https://forums.dovetailgames.com/threads/missing-signaling-functions-in-developer-docs.16740/

Name: registered in GameManagerVC64.dll. Trace: offered by Signal (S02 captures); no call traced.

## Open questions
- Arguments and returns are not traced, only that the name is offered.

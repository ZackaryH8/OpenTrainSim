# GetLinkApproachControl

Status: stub
Script types: signal (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Signal (`Network::cSignalComponent`; access: `Call("GetLinkApproachControl")`; IDB `Network::cSignalComponent::Lua_GetLinkApproachControl`)

## Signature
`GetLinkApproachControl(index) -> number`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| index | number | signal link |

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | number | - | 1 if the link's approach control box is ticked |

## Behaviour
(tbd)

## Timing
(tbd)

## Edge cases
(tbd)

## Evidence
Confidence: usage
- community typings, citing https://forums.dovetailgames.com/threads/missing-signaling-functions-in-developer-docs.16740/

Name: registered in GameManagerVC64.dll. Trace: offered by Signal (S02 captures); no call traced.

## Open questions
- Arguments and returns are not traced, only that the name is offered.

# GetLinkLimitedToYellow

Status: draft
Script types: signal (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Signal (`Network::cSignalComponent`; access: `Call("GetLinkLimitedToYellow")`; IDB `Network::cSignalComponent::Lua_GetLinkLimitedToYellow`)

## Signature
`GetLinkLimitedToYellow(index) -> number`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| index | number | signal link |

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | number | - | 1 if the link's limited aspect box is ticked |

## Behaviour
- Pushes the integer 1 when the link record's `LimitToYellow` (`+16`) is set, else 0, through `PushInt`; 0 also for
  link 0 and for an index past the records (`Network::cSignalComponent::Lua_GetLinkLimitedToYellow` 0x180AE8030).
- It is a number, never a boolean: the Pro / UK colour light scripts test `Call("GetLinkLimitedToYellow", link) ~= 0`,
  which a boolean `false` would pass, holding every signal at yellow.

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

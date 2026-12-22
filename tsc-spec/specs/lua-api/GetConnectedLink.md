# GetConnectedLink

Status: draft
Script types: signal (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Signal (`Network::cSignalComponent`; access: `Call("GetConnectedLink")`; IDB `Network::cSignalComponent::Lua_GetConnectedLink`)

## Signature
`GetConnectedLink(argument, direction, index) -> number`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| argument | string | documented as not used |
| direction | number | documented as not used |
| index | number | start link, usually 0 |

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | number | - | next connected link of the same signal, or -1 |

## Behaviour
-1 means no link, a converging junction set against the start link, or end of track. Slips and crossings can also give -1. Read in IDA: only `index` is read; the walk goes forward from that link and returns the link index of the first signal property found that belongs to the same signal ([signalling.md](../signalling.md)).

## Timing
(tbd)

## Edge cases
(tbd)

## Evidence
Confidence: doc
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/signalling-function-reference

Name: registered in GameManagerVC64.dll. Trace: offered by Signal (S02 captures); no call traced.

## Open questions
- Arguments and returns are not traced, only that the name is offered.

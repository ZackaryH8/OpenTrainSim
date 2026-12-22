# GetNextSignalState

Status: draft
Script types: signal (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Signal (`Network::cSignalComponent`; access: `Call("GetNextSignalState")`; IDB `Network::cSignalComponent::Lua_GetNextSignalState`)

## Signature
`GetNextSignalState(argument, direction, link, index) -> number?`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| argument | string | documented as not used |
| direction | number | 1 = forwards, -1 = backwards |
| link | number | facing of the link to look for |
| index | number | link to start from |

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | number? | - | state of the next signal, "Go" if none is found |

## Behaviour
*Static*: shares its search with [GetNextDistantState](GetNextDistantState.md) (`Network::cSignalComponent::ScriptGetNextSignalState`, 0x180ae6a80). Walks the track to each signal in turn, asks each one's script `GetSignalState()` (-1 = no opinion, keep walking), returns the first other answer, or 0 when nothing is found, the track ends or the walk loops. Only link-index-0 properties count. See [signalling.md](../signalling.md).

## Timing
(tbd)

## Edge cases
(tbd)

## Evidence
Confidence: doc
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/signalling-function-reference

Name: registered in GameManagerVC64.dll. Trace: offered by Signal (S02 captures); no call traced.

## Open questions
- Numeric value of "Go" (0 in the community typings).

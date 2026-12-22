# GetNextDistantState

Status: draft
Script types: signal (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Signal (`Network::cSignalComponent`; access: `Call("GetNextDistantState")`; IDB `Network::cSignalComponent::Lua_GetNextDistantState`)

## Signature
`GetNextDistantState(argument, direction, link, index) -> state`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| argument | string | not used |
| direction | number | search direction, as for GetNextSignalState: 1 forwards, -1 backwards |
| link | number | zero or non-zero: facing of the link to look for |
| index | number | which of this signal's links to start from |

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | number | - | distant state of the next signal found, 0 if none |

## Behaviour
The same search as `GetNextSignalState`; the only difference is which state is asked of the signal found: its distant state instead of its main state. A signal that answers -1 is skipped and the search goes on.

## Timing
Immediate.

## Edge cases
Returns 0 with `-DisableSignals`.

## Evidence
Confidence: static analysis (2026-12-21)

Name: registered in GameManagerVC64.dll. Trace: offered by Signal (S02 captures); no call traced.

## IDA references
- `Network::cSignalComponent::Lua_GetNextDistantState` 0x180ae69c0
- `Network::cSignalComponent::ScriptGetNextSignalState (shared search)` 0x180ae6a80

## Open questions
- None.

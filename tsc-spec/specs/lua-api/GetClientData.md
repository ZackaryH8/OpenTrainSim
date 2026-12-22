# GetClientData

Status: draft
Script types: signal (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Signal (`Network::cSignalComponent`; access: `Call("GetClientData")`; IDB `Network::cSignalComponent::Lua_GetClientData`)

## Signature
`GetClientData() -> string`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | string | - | the signal's primary text, possibly empty |

## Behaviour
Returns the first of the signal's three stored strings (+128). The same string is put on the model as `PrimaryText`, so it is the per-signal text set in the editor.

## Timing
Immediate.

## Edge cases
None found.

## Evidence
Confidence: static analysis (2026-12-21)

Name: registered in GameManagerVC64.dll. Trace: offered by Signal (S02 captures); no call traced.

## IDA references
- `Network::cSignalComponent::Lua_GetClientData` 0x180ae8c50

## Open questions
- That the editor's field for this is the signal's client data is inferred from the use of the string.

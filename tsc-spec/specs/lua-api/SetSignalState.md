# SetSignalState

Status: draft
Script types: signal (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Signal (`Network::cSignalComponent`; access: `Call("SetSignalState")`; IDB `Network::cSignalComponent::Lua_SetSignalState`)

## Signature
`SetSignalState(...) -> nothing`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|

| Return | Type | Units | Meaning |
|---|---|---|---|

## Behaviour
Does nothing: the function returns at once without reading its arguments.

## Timing
Immediate.

## Edge cases
None found.

## Evidence
Confidence: static analysis (2026-12-21)

Name: registered in GameManagerVC64.dll. Trace: offered by Signal (S02 captures); no call traced.

## IDA references
- `Network::cSignalComponent::Lua_SetSignalState` 0x180ae7660

## Open questions
- None.

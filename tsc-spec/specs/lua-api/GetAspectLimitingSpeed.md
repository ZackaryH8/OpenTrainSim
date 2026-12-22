# GetAspectLimitingSpeed

Status: draft
Script types: signal (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Signal (`Network::cSignalComponent`; access: `Call("GetAspectLimitingSpeed")`; IDB `Network::cSignalComponent::Lua_GetAspectLimitingSpeed`)

## Signature
`GetAspectLimitingSpeed() -> number`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | number | - | a stored integer (+152) |

## Behaviour
Returns an integer field that is set to 0 when the component is made. No code that changes it was found, so treat the result as always 0.

## Timing
Immediate.

## Edge cases
Returns nothing if the script has no signal component.

## Evidence
Confidence: static analysis (2026-12-21)

Name: registered in GameManagerVC64.dll. Trace: offered by Signal (S02 captures); no call traced.

## IDA references
- `Network::cSignalComponent::Lua_GetAspectLimitingSpeed` 0x180ae7e00

## Open questions
- A writer may exist that reaches the field through another pointer.

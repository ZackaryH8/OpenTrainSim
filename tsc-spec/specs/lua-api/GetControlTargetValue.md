# GetControlTargetValue

Status: draft
Script types: engine (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Cab controls (`cControlContainer`; access: `Call("GetControlTargetValue")`; IDB `cControlContainer::Lua_GetControlTargetValue`)

## Signature
`GetControlTargetValue(name, index) -> value`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| name | string | control name |
| index | number | 0 for the first control of that name, n for the next ones in turn |

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | number | control units | the value the control is moving towards (+0x18 of the control) |

## Behaviour
The target value of a cab control, as opposed to its current value from `GetControlValue`. Index 0 lookups are cached by name.

## Timing
Immediate.

## Edge cases
Returns nothing if there is no such control.

## Evidence
Confidence: static analysis (2026-12-21)

Name: registered in GameManagerVC64.dll. Trace: offered by Cab controls (S02 captures); no call traced.

## IDA references
- `cControlContainer::Lua_GetControlTargetValue` 0x180bae470
- `cControlContainer::FindControl` 0x180bb11c0

## Open questions
- None.

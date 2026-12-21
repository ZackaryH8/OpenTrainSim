# GetControlValue

Status: draft
Script types: engine (inferred, unconfirmed)
Direction: called by script
Subsystem: [controls](../controls.md)

## Registered by
- Cab controls (`cControlContainer`; access: `Call("GetControlValue")`; IDB `cControlContainer::Lua_GetControlValue`)

## Signature
`GetControlValue(name, index) -> number`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| name | string | control name |
| index | number | control index, usually 0 |

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | number | - | current value |

## Behaviour
Returns the current value.

## Timing
Any time.

## Edge cases
Unknown control: returns nothing (nil).

## Evidence
Confidence: doc
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/engine-function-reference

Name: registered in GameManagerVC64.dll. Static analysis only; not traced.

## Open questions
- None.

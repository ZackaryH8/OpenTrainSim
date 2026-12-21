# SetControlValue

Status: draft
Script types: engine (inferred, unconfirmed)
Direction: called by script
Subsystem: [controls](../controls.md)

## Registered by
- Cab controls (`cControlContainer`; access: `Call("SetControlValue")`; IDB `cControlContainer::Lua_SetControlValue`)

## Signature
`SetControlValue(name, index, value) -> none documented`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| name | string | control name |
| index | number | control index, usually 0 |
| value | number | new value |

| Return | Type | Units | Meaning |
|---|---|---|---|

## Behaviour
Limits the value to the control's minimum and maximum and sets it at once. Does not call `OnControlValueChange`. Works on locked controls.

## Timing
Takes effect immediately.

## Edge cases
Unknown control: nothing happens, no error. Setting the value it already has is allowed, but costs time.

## Evidence
Confidence: doc
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/engine-function-reference

Name: registered in GameManagerVC64.dll. Calls seen in three captures; limits from static analysis.

## Open questions
- None.

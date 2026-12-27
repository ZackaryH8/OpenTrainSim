# OnControlValueChange

Status: draft
Script types: engine (inferred, unconfirmed)
Direction: called by game (callback)
Subsystem: [controls](../controls.md)

## Called by
- cab controls

## Signature
`OnControlValueChange(name, index, value)`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| name | string | control name |
| index | number | always 0 |
| value | number | proposed new value, in the control's own units |

| Return | Type | Units | Meaning |
|---|---|---|---|

## Behaviour
Called when the player, a target or a spring moves a control. `value` is the *proposed* value: the control keeps its old value unless the script calls `SetControlValue`. If the script has no such function, the game sets the value itself. Not called for values set with `SetControlValue`.

## Timing
Once per frame while the control moves, after `Update`. Also once for each cab control at the start, and once for each when a saved game is loaded. Only controls with a cab element of a lever kind are ever reported ([controls](../controls.md), rule 3a).

## Edge cases
If the function raises an error, the game sets the value itself (static analysis).

## Evidence
No public documentation found.

Name: string looked up by GameManagerVC64.dll. Seen in three captures.

## Open questions
- Is index ever anything but 0? The game always passes 0 (static analysis).

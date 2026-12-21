# SetControlTargetValue

Status: stub
Script types: engine (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Cab controls (`cControlContainer`; access: `Call("SetControlTargetValue")`; IDB `cControlContainer::Lua_SetControlTargetValue`)

## Signature
`SetControlTargetValue(name, index, value) -> none documented`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| name | string | control name |
| index | number | control index, usually 0 |
| value | number | target value |

| Return | Type | Units | Meaning |
|---|---|---|---|

## Behaviour
(tbd)

## Timing
(tbd)

## Edge cases
(tbd)

## Evidence
Confidence: usage
- community TypeScript typings for the RailWorks API (local copy; origin URL not recorded)

Name: registered in GameManagerVC64.dll. Trace: offered by Cab controls (S02 captures); no call traced.

## Open questions
- How the control moves to its target (T05).

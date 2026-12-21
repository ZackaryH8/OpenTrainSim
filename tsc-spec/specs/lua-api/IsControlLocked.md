# IsControlLocked

Status: draft
Script types: engine (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Cab controls (`cControlContainer`; access: `Call("IsControlLocked")`; IDB `cControlContainer::Lua_IsControlLocked`)

## Signature
`IsControlLocked(name, index) -> number`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| name | string | control name |
| index | number | control index, usually 0 |

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | number | - | 1 = locked, 0 = unlocked |

## Behaviour
(tbd)

## Timing
(tbd)

## Edge cases
(tbd)

## Evidence
Confidence: doc
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/engine-function-reference
- community TypeScript typings for the RailWorks API (local copy; origin URL not recorded)

Name: registered in GameManagerVC64.dll. Trace: offered by Cab controls (S02 captures); no call traced.

## Open questions
- The docs list no arguments; name and index come from the community typings.

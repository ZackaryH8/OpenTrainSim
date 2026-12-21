# GetControlMaximum

Status: draft
Script types: engine (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Cab controls (`cControlContainer`; access: `Call("GetControlMaximum")`; IDB `cControlContainer::Lua_GetControlMaximum`)

## Signature
`GetControlMaximum(name, index) -> number`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| name | string | control name |
| index | number | control index, usually 0 |

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | number | - | maximum value |

## Behaviour
(tbd)

## Timing
(tbd)

## Edge cases
(tbd)

## Evidence
Confidence: doc
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/engine-function-reference

Name: registered in GameManagerVC64.dll. Trace: offered by Cab controls (S02 captures); no call traced.

## Open questions
- Arguments and returns are not traced, only that the name is offered.

# LockControl

Status: draft
Script types: engine (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Cab controls (`cControlContainer`; access: `Call("LockControl")`; IDB `cControlContainer::Lua_LockControl`)

## Signature
`LockControl(name, index, locked) -> none documented`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| name | string | control name |
| index | number | control index, usually 0 |
| locked | boolean | true = lock, false = unlock |

| Return | Type | Units | Meaning |
|---|---|---|---|

## Behaviour
A locked control can no longer be moved by the user.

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

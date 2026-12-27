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
A locked control can no longer be moved by the player. Scripts can still set it. Each control has its own flag, apart from the one of `LockControls`.

## Timing
Immediate.

## Edge cases
An unknown control: nothing happens. A saved game keeps the flag.

## Evidence
Confidence: doc
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/engine-function-reference

Name: registered in GameManagerVC64.dll. Trace: offered by Cab controls (S02 captures); no call traced.

## Open questions
- None.

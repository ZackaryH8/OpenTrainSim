# LookAtControl

Status: draft
Script types: scenario (traced); other scripts can reach it through `SysCall` too
Direction: called by script
Subsystem: (tbd)

## Registered by
- ScenarioManager (`cScenarioManager`; access: `SysCall("ScenarioManager:LookAtControl")`; IDB `cScenarioManager::Lua_LookAtControl`)

## Signature
`LookAtControl(controlName, lerpTime, duration, zoom) -> none documented`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| controlName | string | control |
| lerpTime | number | s to reach the control |
| duration | number | s to stay |
| zoom | number | 0 (wide) to 1 (closest) |

| Return | Type | Units | Meaning |
|---|---|---|---|

## Behaviour
Changes to the cab camera. Over `lerpTime` it turns and zooms evenly until it points at the control, then keeps pointing at it
for `duration`; then the player has the view back, where it is.

## Timing
Starts in the next frame.

## Edge cases
An unknown control: only the change to the cab camera happens.

## Evidence
Confidence: doc
- http://ts1sdk.dovetailgames.com/reference-manual/ts-new-features/train-simulator-2014

Name: registered in GameManagerVC64.dll. Trace: offered by ScenarioManager (S02 captures); no call traced.

## Open questions
- None.

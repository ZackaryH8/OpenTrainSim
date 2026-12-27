# LookAt

Status: draft
Script types: scenario (traced); other scripts can reach it through `SysCall` too
Direction: called by script
Subsystem: (tbd)

## Registered by
- CameraManager (`cCameraManager`; access: `SysCall("CameraManager:LookAt")`; IDB `cCameraManager::Lua_LookAt`)

## Signature
`LookAt(name) -> boolean`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| name | string | rail vehicle number or object name |

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | number | - | 1 if found, otherwise 0 (0 traced) |

## Behaviour
Looks for a named object of the scenario first, then for a rail vehicle with that number.

- Free camera: turns to it at once, and stops moving. It does not follow it.
- External camera: takes it as its target.
- Any other camera: nothing happens.

## Timing
Immediate.

## Edge cases
The result only says whether it was found, not whether the camera turned.

## Evidence
Confidence: doc
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/scenario-function-reference

Name: registered in GameManagerVC64.dll. Trace: offered by CameraManager (S02 captures).

## Open questions
- None.

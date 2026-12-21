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
For a named object, only the free camera looks at it.

## Timing
(tbd)

## Edge cases
(tbd)

## Evidence
Confidence: doc
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/scenario-function-reference

Name: registered in GameManagerVC64.dll. Trace: offered by CameraManager (S02 captures).

## Open questions
- Only a few calls traced.

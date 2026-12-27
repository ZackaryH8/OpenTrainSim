# JumpTo

Status: draft
Script types: scenario (traced); other scripts can reach it through `SysCall` too
Direction: called by script
Subsystem: (tbd)

## Registered by
- CameraManager (`cCameraManager`; access: `SysCall("CameraManager:JumpTo")`; IDB `cCameraManager::Lua_JumpTo`)

## Signature
`JumpTo(longitude, latitude, height) -> boolean`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| longitude | number | longitude |
| latitude | number | latitude |
| height | number | metres above the ground there |

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | number | - | 1 if the camera could move (traced), otherwise 0 |

## Behaviour
Moves the free camera there, if it is the one in use. The place is worked out with the route's map projection
([xml files](../formats/xml-files.md), "Map projection").

## Timing
Immediate.

## Edge cases
Any other camera: nothing moves and it gives 0. `ActivateCamera("FreeCamera")` just before is enough.

## Evidence
Confidence: doc
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/scenario-function-reference

Name: registered in GameManagerVC64.dll. Trace: offered by CameraManager (S02 captures).

## Open questions
- None.

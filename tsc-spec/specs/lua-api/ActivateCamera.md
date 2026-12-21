# ActivateCamera

Status: draft
Script types: scenario (traced); other scripts can reach it through `SysCall` too
Direction: called by script
Subsystem: (tbd)

## Registered by
- CameraManager (`cCameraManager`; access: `SysCall("CameraManager:ActivateCamera")`; IDB `cCameraManager::Lua_ActivateCamera`)

## Signature
`ActivateCamera(name, time) -> none documented`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| name | string | CabCamera, ExternalCamera, HeadOutCamera, TrackSideCamera, CarriageCamera, CouplingCamera, YardCamera, FreeCamera or a user camera |
| time | number | s before reverting, 0 = never |

| Return | Type | Units | Meaning |
|---|---|---|---|

## Behaviour
(tbd)

## Timing
(tbd)

## Edge cases
(tbd)

## Evidence
Confidence: doc
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/scenario-function-reference

Name: registered in GameManagerVC64.dll. Trace: offered by CameraManager (S02 captures).

## Open questions
- The docs spell one name TrackSideCamrea; the typings use TrackSideCamera.

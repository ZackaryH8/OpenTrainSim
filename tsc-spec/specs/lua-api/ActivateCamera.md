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
Changes to that camera. The eight names are compared without case; any other name is a camera placed in the scenario
([scenarios](../scenarios.md), "Named objects and placed cameras"). With a time above 0 the camera in use before comes back when
it runs out. That is the last of the eight kinds: a placed camera has no number of its own (`SetCamera` 0x180918F60), so it never
comes back itself. A timed view over a placed camera ends in the view from before that (`PrevCamIndex`, 0x18091C3A0, 0x180916680).
There is one timer; views do not nest.

## Timing
Immediate.

## Edge cases
An empty or unknown name does nothing. Any other change of camera, also by the player, cancels the return.

## Evidence
Confidence: doc
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/scenario-function-reference

Name: registered in GameManagerVC64.dll. Trace: offered by CameraManager (S02 captures).

## IDA references
- `cCameraManager::Lua_ActivateCamera` 0x18091C3A0

## Open questions
- None.

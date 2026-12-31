# getNearPosition

Status: draft
Script types: ? (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Position/orientation (`cPosOri`; access: `Call("getNearPosition")`; IDB `cPosOri::Lua_getNearPosition`)

## Signature
`getNearPosition() -> number, number, number`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | number | m | x |
| 2 | number | m | y |
| 3 | number | m | z |

## Behaviour
Position relative to a moving origin centred on the camera's current tile.

The implementation (`cPosOri::Lua_getNearPosition`, 0x1808fb000) resolves the position/orientation component of the object the script is called on (the named child component for `Call("Name:getNearPosition")`) and pushes three numbers, or returns no values if that component does not exist.

The position is the component's own far matrix (`cFarMatrix`, +48 of `cPosOri`): a tile pair (integers) plus an offset inside the 1024 m tile. `cFarMatrix::GetNearPosition` (0x1805b4450) returns
`x = (tileX - originX)·1024 + offX`, `z = (tileZ - originZ)·1024 + offZ`, and `y` = the stored height unchanged, where `origin` is the global floating-origin tile `g_FarOriginTile` (0x18171cdd0), the tile the renderer currently centres on (set by the graphics engine, the terrain manager and the track network; normally the camera's tile). The numbers are therefore world coordinates minus the tile origin, in metres. The origin tile follows the camera with
a delay (`cGraphicsEngine::sub_18090A690`, 0x18090a690): it becomes the camera's tile only when the camera is nearer to
that tile's south-west corner than to the present one's. A child of a container (a signal's head, its lamps) has a
matrix of its own, written by `cEntityContainer::UpdateChildMatrices` (0x1806f6350): the route's adjustment
(`StaticChildrenMatrix`) first, then the matrix in the parent's blueprint, then the parent's own place.
A child whose blueprint entry has a `ParentNodeName` that the parent's model has takes that node's matrix in place of the
parent's (`cAnimObjectRender::vf7` 0x1808ede60 finds the node, `vf6` 0x1808edbe0 reads its matrix). No installed signal
has one; 12 vehicle children do, 11 of them `Sparks` on `panto_3`, and no script asks for their place. (Another install has more:
the drivers of the Pegnitztalbahn BR612, on `driver_point`.)

On an animated model the node is the first whose name starts with `ParentNodeName`, ignoring case (IDA `sub_181139A30`,
`sub_18075DD60`); on a plain one the whole name must match.
"Animated" needs a `cAnimObjectRenderBlueprint` with at least one entry in its `AnimSet`: only then does
`cAnimObjectRender::vf20_o8` (0x1808edfc0) make the animation controller the search goes through.

Such a child moves as part of the change of animation: `SetTime` and `AddTime` work out all the node matrices (0x1808efbf0)
and send the entity message 6, on which `cEntityContainer::ProcessMessage` (0x1806f4aa0) places the children again. So
`getNearPosition` gives the new place later in the same script call. Every container does this, so a child of a child follows
its own parent's nodes too. Drawing uses the same matrix.

A container makes its children in blueprint order (`cEntityContainer::vf8` 0x1806f2d00). It makes none whose blueprint is
not found, nor one of a blueprint the container is itself in. `StaticChildrenMatrix` is numbered by the children made, not
by the blueprint's entries.

A rail vehicle's own position is its model's origin: `cRailVehicle::CalculateWorldPosition` (0x180c0f880) works it out
from the bogies, `cRailVehicle::SetPoseFromPhysics` (0x180c0a630) from the physics body less its collision centre. Each
write tells the entity (`sub_1808F9C20`, message 3), and `cEntityContainer::ProcessMessage` (0x1806f4aa0) then places the
vehicle's children as above. So a named child of a vehicle gives its own place, not the vehicle's.
`setNearPosition` (0x1808fb120) is the inverse (`cFarMatrix::SetFromNearPosition`, 0x1805b44b0).

## Timing
(tbd)

## Edge cases
(tbd)

## Evidence
Confidence: static analysis + doc
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/engine-function-reference
- http://ts1sdk.dovetailgames.com/reference-manual/scripting-function-reference/signalling-function-reference

Name: registered in GameManagerVC64.dll. Trace: offered by Position/orientation (S02 captures); no call traced.

## Open questions
- Arguments and returns are not traced, only that the name is offered.

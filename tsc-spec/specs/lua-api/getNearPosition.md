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
`x = (tileX - originX)·1024 + offX`, `z = (tileZ - originZ)·1024 + offZ`, and `y` = the stored height unchanged, where `origin` is the global floating-origin tile `g_FarOriginTile` (0x18171cdd0), the tile the renderer currently centres on (set by the graphics engine, the terrain manager and the track network; normally the camera's tile). The numbers are therefore world coordinates minus the tile origin, in metres. Whether the component's matrix for a vehicle child equals that node's world transform (Y value, X/Z within the tile) depends on who updates the matrix; the call itself adds no node transform. `setNearPosition` (0x1808fb120) is the inverse (`cFarMatrix::SetFromNearPosition`, 0x1805b44b0).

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
- Which code writes a vehicle child component's far matrix (so whether it includes the node transform).

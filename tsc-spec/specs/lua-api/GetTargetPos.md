# GetTargetPos

Status: draft
Script types: camera blueprint scripts only (none exists)
Direction: called by script
Subsystem: camera-input

## Registered by
- Camera (`cCameraUpdate`; access: `Call("GetTargetPos")`; IDB `cCameraUpdate::Lua_GetTargetPos`)

## Signature
`GetTargetPos() -> x, y, z`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | number | m | target position X |
| 2 | number | m | target position Y |
| 3 | number | m | target position Z |

## Behaviour
Position of the entity the camera is looking at, in the same frame as [getNearPosition](getNearPosition.md): both ask the
entity's position component the same question and push its three numbers.

No script can reach it: it is only registered for the script of a camera blueprint, and none of them has one.

## Timing
Immediate.

## Edge cases
Returns nothing when the camera has no target (or the component asked is not a camera).

## Evidence
Confidence: static analysis (2026-12-27)

Name: registered in GameManagerVC64.dll. No trace yet.

## IDA references
- `cCameraUpdate::Lua_GetTargetPos` 0x1809e6990
- `cCameraUpdate::GetTarget` 0x1809e5b80
- `cPosOri::GetNearPosition` 0x1808fa630 (also behind `getNearPosition`, `cPosOri::Lua_getNearPosition` 0x1808fb000)

## Open questions
- None.

The engine does not implement it: nothing could call it.

# GetTargetPos

Status: draft
Script types: ? (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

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
Position of the entity the camera is looking at, in the same frame as [getNearPosition](getNearPosition.md).

No script can reach it: it is only registered for the script of a camera blueprint, and none of them has one.

## Timing
Immediate.

## Edge cases
Returns nothing when the camera has no target.

## Evidence
Confidence: static analysis (2026-12-21)

Name: registered in GameManagerVC64.dll. No trace yet.

## IDA references
- `cCameraUpdate::Lua_GetTargetPos` 0x1809e6990

## Open questions
- None.

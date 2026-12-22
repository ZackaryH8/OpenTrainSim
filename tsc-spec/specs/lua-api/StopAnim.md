# StopAnim

Status: draft
Script types: scenario? (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Scenario-placed animated model (`cScenarioAnimRender`; access: `Call("StopAnim")`; IDB `cScenarioAnimRender::Lua_StopAnim`)

## Signature
`StopAnim(name) -> seconds`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| name | string | animation name |

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | number | s | position of the animation, or -1 for an unknown name |

## Behaviour
If `name` is the animation playing now, stops it. Another known animation is left alone. Either way the position of `name` is returned.

## Timing
Immediate.

## Edge cases
None found.

## Evidence
Confidence: static analysis (2026-12-21)

Name: registered in GameManagerVC64.dll. No trace yet.

## IDA references
- `cScenarioAnimRender::Lua_StopAnim` 0x1809b4280

## Open questions
- Names are matched case-insensitively by hash; no stock script call has been seen.

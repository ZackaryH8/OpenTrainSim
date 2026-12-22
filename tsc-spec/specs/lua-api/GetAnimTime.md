# GetAnimTime

Status: draft
Script types: scenario? (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Scenario-placed animated model (`cScenarioAnimRender`; access: `Call("GetAnimTime")`; IDB `cScenarioAnimRender::Lua_GetAnimTime`)

## Signature
`GetAnimTime(name) -> seconds`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| name | string | animation name |

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | number | s | current position, 0 for an unknown name |

## Behaviour
Current position of the named animation.

## Timing
Immediate.

## Edge cases
None found.

## Evidence
Confidence: static analysis (2026-12-21)

Name: registered in GameManagerVC64.dll. No trace yet.

## IDA references
- `cScenarioAnimRender::Lua_GetAnimTime` 0x1809b4b20

## Open questions
- Names are matched case-insensitively by hash; no stock script call has been seen.

# SetAnimTime

Status: draft
Script types: scenario? (inferred, unconfirmed)
Direction: called by script
Subsystem: (tbd)

## Registered by
- Scenario-placed animated model (`cScenarioAnimRender`; access: `Call("SetAnimTime")`; IDB `cScenarioAnimRender::Lua_SetAnimTime`)

## Signature
`SetAnimTime(name, time) -> seconds`

| Arg | Type | Meaning, units, allowed values |
|---|---|---|
| name | string | animation name |
| time | number | seconds, clamped to 0..length |

| Return | Type | Units | Meaning |
|---|---|---|---|
| 1 | number | s | the time stored (after clamping), or -1 for an unknown name |

## Behaviour
Moves the named animation to `time`.

## Timing
Immediate.

## Edge cases
An unknown name changes nothing.

## Evidence
Confidence: static analysis (2026-12-21)

Name: registered in GameManagerVC64.dll. No trace yet.

## IDA references
- `cScenarioAnimRender::Lua_SetAnimTime` 0x1809b4720

## Open questions
- Names are matched case-insensitively by hash; no stock script call has been seen.
